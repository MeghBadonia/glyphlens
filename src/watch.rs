//! Watches the screen and decides when to ask Gemma.
use crate::capture::{self, changed, fingerprint, replaced, Begin, Capture, Screen};
use crate::ollama::{parse, Answer, Event, Job, Request, Sure};
use crate::question::{self, Match, Question};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Cmd {
    Now,
    Deep,
    AddPage,
    ClearPages,
    Pause(bool),
    Model(String),
    /// A new system prompt.
    Prompt(String),
    Gap(Duration),
    Share,
    /// Forget every answer.
    Forget,
    /// Watch the monitor with this id.
    Pick(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Busy {
    No,
    Reading,
    /// Solving, with the number of the attempt.
    Try(u8),
    Judging,
}

pub enum Msg {
    Picking,
    Choose(Vec<Screen>),
    Watching,
    Busy(Busy),
    Pages(usize),
    /// A new question, before its answer is ready.
    Solving(Answer),
    /// A question with this answer already, which stays as it is.
    Same(Answer),
    /// A new answer, and the full question for recognising it later.
    Answer(Answer, String),
    /// Nothing on the screen asks a question.
    NoQuestion,
    Error(String),
}

pub struct Setup {
    pub image: Option<PathBuf>,
    pub model: String,
    pub prompt: String,
    /// Saved answers with their full questions.
    pub known: Vec<(Answer, String)>,
    pub gap: Duration,
}

const SETTLE: Duration = Duration::from_millis(700);
const TICK: Duration = Duration::from_millis(150);

/// Attempts at each question.
const TRIES: usize = 3;

/// What a request is for.
enum Step {
    Read,
    /// Is this question, which looks like a known one, really the same?
    Compare(Question, Target),
    Try,
    Judge,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Work,
    Known(usize),
}

struct Running {
    job: Job,
    step: Step,
    fp: Vec<i32>,
    /// The picture it is about.
    frame: Arc<Vec<u8>>,
}

/// The question being solved. It keeps its own picture, so typing or scrolling doesn't disturb it.
struct Work {
    q: Question,
    /// The remembered answer that this one replaces.
    old: Option<Answer>,
    frame: Arc<Vec<u8>>,
    pages: Vec<Arc<Vec<u8>>>,
    deep: bool,
    /// Tries so far, counting those that gave no answer.
    tried: usize,
    answers: Vec<Answer>,
    seed: u32,
    started: Instant,
}

/// A solved question, with every way it has been read.
struct Known {
    full: Vec<String>,
    pages: Vec<Arc<Vec<u8>>>,
    answer: Answer,
}

/// The newest known question that matches, or the one most like it.
fn find(q: &Question, work: Option<&Work>, known: &[Known], pages: &[Arc<Vec<u8>>]) -> Option<(Target, bool)> {
    let mut best: Option<(f32, Target)> = None;
    let work = work.into_iter().filter(|w| w.pages == pages).map(|w| (Target::Work, &w.q.full));
    let old = known.iter().enumerate().rev().filter(|(_, k)| k.pages == pages).flat_map(|(i, k)| k.full.iter().map(move |f| (Target::Known(i), f)));
    for (t, full) in work.chain(old) {
        match question::same(q, full) {
            Match::Yes => return Some((t, true)),
            Match::Near(like) if best.map_or(true, |b| like > b.0) => best = Some((like, t)),
            _ => {}
        }
    }
    best.map(|b| (b.1, false))
}

pub fn run(s: Setup, rx: Receiver<Cmd>, send: impl Fn(Msg)) {
    let mut cap: Option<Capture> = None;
    let mut share = s.image.is_none();
    let mut pick: Option<u32> = None;
    if !share {
        send(Msg::Watching);
    }
    let (mut model, mut gap, mut paused) = (s.model.clone(), s.gap, false);
    let mut prompt = s.prompt.clone();
    let mut pages: Vec<Arc<Vec<u8>>> = vec![];
    let mut frame: Option<Arc<Vec<u8>>> = None;
    // The screen now, and when it was last read.
    let (mut now_fp, mut read_fp): (Vec<i32>, Vec<i32>) = (vec![], vec![]);
    let mut moved = Instant::now();
    let mut moving_since: Option<Instant> = None;
    let mut last_read: Option<Instant> = None;
    let mut hold: Option<Instant> = None;
    let mut job: Option<Running> = None;
    let mut work: Option<Work> = None;
    let mut known: Vec<Known> = s.known.iter().filter(|k| !k.1.is_empty()).map(|(a, f)| Known { full: vec![f.clone()], pages: vec![], answer: a.clone() }).collect();
    // The answer in the window, and the screen it belongs to.
    let mut shown: Option<(Answer, Vec<i32>, Question)> = None;
    let mut force: Option<bool> = None; // Some(deep): solve again, even if the answer is known
    let mut asked: Option<bool> = None; // the same, while the question is being read
    let mut seed = 0;
    loop {
        if share || pick.is_some() {
            share = false;
            (job, work, shown, cap, frame, asked) = (None, None, None, None, None, None);
            (now_fp, read_fp) = (vec![], vec![]);
            send(Msg::Busy(Busy::No));
            send(Msg::Picking);
            let got = match pick.take() {
                Some(id) => capture::start(id).map(Begin::Started),
                None => capture::begin(),
            };
            match got {
                Ok(Begin::Started(c)) => {
                    cap = Some(c);
                    hold = None;
                    send(Msg::Watching);
                }
                Ok(Begin::Choose(v)) => send(Msg::Choose(v)),
                Err(e) => send(Msg::Error(format!("{e:#}\nPress W to choose a screen."))),
            }
        }
        match rx.recv_timeout(TICK) {
            Ok(Cmd::Now) => force = Some(false),
            Ok(Cmd::Deep) => force = Some(true),
            Ok(Cmd::AddPage) => {
                if let Some(f) = &frame {
                    if pages.len() < 6 && pages.last() != Some(f) {
                        pages.push(f.clone());
                    }
                    send(Msg::Pages(pages.len()));
                }
            }
            Ok(Cmd::ClearPages) => {
                pages.clear();
                send(Msg::Pages(0));
            }
            Ok(Cmd::Pause(p)) => paused = p,
            Ok(Cmd::Model(m)) => {
                // Start a running request again, so a switch takes effect at once.
                if m != model {
                    force = force.or(asked).or(work.as_ref().map(|w| w.deep));
                }
                model = m;
                hold = None; // the last failure may have been about the old model
            }
            Ok(Cmd::Prompt(p)) => {
                if p != prompt {
                    force = force.or(asked).or(work.as_ref().map(|w| w.deep));
                }
                prompt = p;
            }
            Ok(Cmd::Gap(g)) => gap = g,
            Ok(Cmd::Forget) => {
                known.clear();
                (job, work, shown, asked) = (None, None, None, None);
                send(Msg::Busy(Busy::No));
            }
            Ok(Cmd::Share) => {
                share = s.image.is_none();
                continue;
            }
            Ok(Cmd::Pick(id)) => {
                pick = Some(id);
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        // Newest picture. Identical pictures are skipped, so a still screen costs almost nothing.
        let new = match (&s.image, &cap) {
            (Some(p), _) => std::fs::read(p).ok().map(Arc::new),
            (_, Some(c)) => {
                let mut g = c.shared.lock().unwrap();
                if let Some(d) = g.dead.take() {
                    drop(g);
                    (cap, job, work, frame, asked) = (None, None, None, None, None);
                    send(Msg::Busy(Busy::No));
                    send(Msg::Error(format!("{d}\nPress W to choose a screen again.")));
                    continue;
                }
                g.frame.clone()
            }
            _ => None,
        };
        if let Some(n) = new {
            let same = frame.as_ref().is_some_and(|f| Arc::ptr_eq(f, &n) || *f == n);
            if !same {
                if let Ok(fp) = fingerprint(&n) {
                    if changed(&now_fp, &fp) {
                        moved = Instant::now();
                        moving_since.get_or_insert(moved);
                    }
                    now_fp = fp;
                    frame = Some(n);
                }
            }
        }
        let still = moved.elapsed() > SETTLE;
        if still {
            moving_since = None;
        }

        // Progress of a running request.
        let done = job.as_mut().and_then(|r| r.job.poll());
        if let Some(ev) = done {
            let r = job.take().unwrap();
            let mut solve: Option<Question> = None;
            match (ev, r.step) {
                (Event::Failed(e), _) => {
                    hold = Some(Instant::now() + Duration::from_secs(60));
                    send(Msg::Error(format!("{e}\nTrying again in 1 minute, or press Enter.")));
                    if work.is_none() {
                        read_fp.clear();
                    }
                }
                (Event::Done(t), Step::Read) => match question::read(&t) {
                    None => {
                        asked = None;
                        // Scrolling the question away doesn't end work on it, and doesn't hide code
                        // that is being copied or the answer to a question that is mostly still there.
                        let keep = work.is_some() || shown.as_ref().is_some_and(|(a, fp, _)| !a.code.is_empty() || !replaced(fp, &r.fp));
                        if !keep {
                            shown = None;
                            send(Msg::NoQuestion);
                        }
                    }
                    Some(q) if asked.is_some() => solve = Some(q),
                    // A highlight goes away with the next click. Its question is still the one to show,
                    // until another is highlighted or it leaves the screen.
                    Some(q) if !q.picked && work.as_ref().map(|w| &w.q).or(shown.as_ref().map(|s| &s.2)).is_some_and(|p| p.picked && question::holds(&q.full, &p.full)) => {}
                    Some(q) => match find(&q, work.as_ref(), &known, &pages) {
                        Some((Target::Work, true)) => {}
                        Some((Target::Known(i), true)) => {
                            work = None;
                            shown = Some((known[i].answer.clone(), r.fp, q));
                            send(Msg::Same(known[i].answer.clone()));
                        }
                        Some((t, false)) => {
                            let old = match t {
                                Target::Work => &work.as_ref().unwrap().q.full,
                                Target::Known(i) => &known[i].full[0],
                            };
                            let req = Request { model: model.clone(), prompt: String::new(), deep: false, seed: None, note: question::compare(old), pages: pages.clone(), frame: r.frame.clone() };
                            match Job::start(req) {
                                Ok(j) => job = Some(Running { job: j, step: Step::Compare(q, t), fp: r.fp, frame: r.frame.clone() }),
                                Err(_) => read_fp.clear(),
                            }
                        }
                        None => solve = Some(q),
                    },
                },
                (Event::Done(t), Step::Compare(q, target)) => {
                    let t = t.to_uppercase();
                    if t.contains("SAME") && !t.contains("DIFFERENT") {
                        if let Target::Known(i) = target {
                            work = None;
                            known[i].full.push(q.full.clone()); // recognised at once next time
                            shown = Some((known[i].answer.clone(), r.fp, q));
                            send(Msg::Same(known[i].answer.clone()));
                        }
                    } else {
                        solve = Some(q);
                    }
                }
                (Event::Done(t), Step::Try) => {
                    if let Some(w) = &mut work {
                        w.tried += 1;
                        w.answers.extend(parse(&t).filter(|a| !a.answer.is_empty() || !a.code.is_empty() || !a.letters.is_empty()));
                    }
                }
                (Event::Done(t), Step::Judge) => {
                    if let Some(w) = work.take() {
                        let i = question::verdict(&t, w.answers.len()).unwrap_or(0);
                        finish(w, i, Sure::Low, &model, &mut known, &mut shown, &r.fp, &send);
                    }
                }
            }
            if let Some(q) = solve {
                // Solving again on request replaces the remembered answer once the new one is ready.
                let old = match find(&q, None, &known, &pages) {
                    Some((Target::Known(i), exact)) if asked.is_some() && (exact || shown.as_ref().is_some_and(|s| s.0 == known[i].answer)) => Some(known[i].answer.clone()),
                    _ => None,
                };
                let deep = asked.take().unwrap_or(false);
                seed += 10;
                send(Msg::Solving(Answer { question: q.show.clone(), answer: "Checking...".into(), model: model.clone(), ..Default::default() }));
                shown = None;
                work = Some(Work { q, old, frame: r.frame, pages: pages.clone(), deep, tried: 0, answers: vec![], seed, started: Instant::now() });
            }
            if job.is_none() && work.is_none() {
                send(Msg::Busy(Busy::No));
            }
        }
        // A reading of a screen that has changed since is no use. Solving goes on, unless much of
        // the screen changed: then the new question comes first.
        if job.as_ref().is_some_and(|r| still && !paused && if matches!(r.step, Step::Read | Step::Compare(..)) { changed(&r.fp, &now_fp) } else { replaced(&read_fp, &now_fp) }) {
            job = None;
            read_fp.clear();
            last_read = None;
            send(Msg::Busy(Busy::Reading));
        }

        let Some(f) = frame.clone() else { continue };
        if force.is_some() {
            (job, work) = (None, None);
            asked = force.take();
            read_fp.clear();
            last_read = None;
        } else if hold.is_some_and(|t| Instant::now() < t) || job.is_some() {
            continue;
        }
        hold = None;
        let ready = still || asked.is_some() || moving_since.is_some_and(|t| t.elapsed() > Duration::from_secs(10));
        let due = last_read.map_or(true, |t| t.elapsed() >= gap);
        let (step, req) = if asked.is_some() || !paused && ready && due && changed(&read_fp, &now_fp) {
            last_read = Some(Instant::now());
            moving_since = None;
            read_fp = now_fp.clone();
            send(Msg::Busy(Busy::Reading));
            (Step::Read, Request { model: model.clone(), prompt: question::READ.into(), deep: false, seed: None, note: String::new(), pages: pages.iter().filter(|p| **p != f).cloned().collect(), frame: f.clone() })
        } else if let Some(w) = &work {
            let vote = question::vote(&w.answers);
            let ask = |deep, n: usize, prompt: String, note| Request { model: model.clone(), prompt, deep, seed: Some(w.seed + n as u32), note, pages: w.pages.clone(), frame: w.frame.clone() };
            match vote {
                Some((i, n)) => {
                    let sure = if n == w.answers.len() { Sure::High } else { Sure::Medium };
                    finish(work.take().unwrap(), i, sure, &model, &mut known, &mut shown, &read_fp, &send);
                    send(Msg::Busy(Busy::No));
                    continue;
                }
                None if w.tried < TRIES => {
                    send(Msg::Busy(Busy::Try(w.tried as u8 + 1)));
                    // The last attempt settles it, so it gets to think first.
                    (Step::Try, ask(w.deep || w.tried + 1 == TRIES, w.tried, prompt.clone(), question::solve(&w.q)))
                }
                None if w.answers.len() > 1 => {
                    send(Msg::Busy(Busy::Judging));
                    (Step::Judge, ask(true, TRIES, String::new(), question::judge(&w.q, &w.answers)))
                }
                None => {
                    let w = work.take().unwrap();
                    if w.answers.is_empty() {
                        send(Msg::NoQuestion);
                    } else {
                        finish(w, 0, Sure::Low, &model, &mut known, &mut shown, &read_fp, &send);
                    }
                    send(Msg::Busy(Busy::No));
                    continue;
                }
            }
        } else {
            continue;
        };
        match Job::start(req) {
            Ok(j) => job = Some(Running { job: j, step, fp: read_fp.clone(), frame: f }),
            Err(e) => {
                hold = Some(Instant::now() + Duration::from_secs(60));
                if work.is_none() {
                    read_fp.clear();
                }
                send(Msg::Busy(Busy::No));
                send(Msg::Error(format!("{e:#}\nTrying again in 1 minute, or press Enter.")));
            }
        }
    }
}

/// Shows the chosen answer and remembers it.
fn finish(w: Work, i: usize, sure: Sure, model: &str, known: &mut Vec<Known>, shown: &mut Option<(Answer, Vec<i32>, Question)>, fp: &[i32], send: &impl Fn(Msg)) {
    let mut a = w.answers[i].clone();
    a.question = w.q.show.clone();
    // Code is hardly ever written the same way twice, so a judge choosing it is normal.
    a.sure = if sure == Sure::Low && !a.code.is_empty() { Sure::Medium } else { sure };
    a.checked = w.answers.len() > 1;
    a.model = model.into();
    a.secs = w.started.elapsed().as_secs_f32();
    let mut full = vec![w.q.full.clone()];
    known.retain_mut(|k| {
        let stays = w.old.as_ref() != Some(&k.answer);
        if !stays {
            full.append(&mut k.full);
        }
        stays
    });
    // A question that used added pages can't be recognised without them, so it isn't for later runs.
    send(Msg::Answer(a.clone(), if w.pages.is_empty() { w.q.full.clone() } else { String::new() }));
    *shown = Some((a.clone(), fp.to_vec(), w.q));
    known.push(Known { full, pages: w.pages, answer: a });
}

pub fn spawn(s: Setup, rx: Receiver<Cmd>, tx: Sender<Msg>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        run(s, rx, move |m| {
            let _ = tx.send(m);
            wake();
        })
    });
}
