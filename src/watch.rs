//! Watches the screen and decides when to ask Gemma.
use crate::capture::{self, changed, fingerprint, Begin, Capture, Screen};
use crate::ollama::{Answer, Event, Job, Reply, Request, Sure};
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
    Gap(Duration),
    Share,
    /// Watch the monitor with this id.
    Pick(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Busy {
    No,
    Reading,
    Checking,
}

pub enum Msg {
    Picking,
    Choose(Vec<Screen>),
    Watching,
    Busy(Busy),
    Pages(usize),
    Partial(Answer),
    Answer(Answer),
    /// Replaces the last answer after a double-check.
    Revised(Answer),
    NoQuestion,
    Error(String),
}

pub struct Setup {
    pub image: Option<PathBuf>,
    pub model: String,
    pub gap: Duration,
}

const SETTLE: Duration = Duration::from_millis(700);
const TICK: Duration = Duration::from_millis(150);

struct Running {
    job: Job,
    fp: Vec<i32>,
    frame: Arc<Vec<u8>>,
    check: Option<Answer>,
}

pub fn run(s: Setup, rx: Receiver<Cmd>, send: impl Fn(Msg)) {
    let mut cap: Option<Capture> = None;
    let mut share = s.image.is_none();
    let mut pick: Option<u32> = None;
    if !share {
        send(Msg::Watching);
    }
    let (mut model, mut gap, mut paused) = (s.model.clone(), s.gap, false);
    let mut pages: Vec<Arc<Vec<u8>>> = vec![];
    let mut frame: Option<Arc<Vec<u8>>> = None;
    let (mut now_fp, mut done_fp): (Vec<i32>, Vec<i32>) = (vec![], vec![]);
    let mut moved = Instant::now();
    let mut moving_since: Option<Instant> = None;
    let mut last_start: Option<Instant> = None;
    let mut hold: Option<Instant> = None;
    let mut prev = String::new();
    let mut job: Option<Running> = None;
    let mut force: Option<bool> = None; // Some(deep)
    loop {
        if share || pick.is_some() {
            share = false;
            (job, cap, frame) = (None, None, None);
            (now_fp, done_fp) = (vec![], vec![]);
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
                if let Some(r) = job.as_ref().filter(|r| r.check.is_none() && m != model) {
                    force = Some(r.job.deep);
                }
                model = m;
                hold = None; // the last failure may have been about the old model
            }
            Ok(Cmd::Gap(g)) => gap = g,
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
                    (cap, job, frame) = (None, None, None);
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
        if let Some(r) = &mut job {
            let ev = r.job.poll();
            let check = r.check.is_some();
            match ev {
                Some(Event::Partial(a)) if !check => send(Msg::Partial(a)),
                Some(Event::Done(reply)) => {
                    let r = job.take().unwrap();
                    done_fp = r.fp.clone();
                    let mut again = None;
                    match reply {
                        Reply::Answer(mut a) => {
                            if check {
                                a.checked = true;
                                prev = a.question.clone();
                                send(Msg::Revised(a));
                            } else {
                                prev = a.question.clone();
                                if a.sure == Sure::Low && !r.job.deep {
                                    again = Some(a.clone());
                                }
                                send(Msg::Answer(a));
                            }
                        }
                        Reply::NoQuestion if !check => {
                            prev.clear();
                            send(Msg::NoQuestion);
                        }
                        _ => {}
                    }
                    send(Msg::Busy(Busy::No));
                    // Unsure: solve it again independently, this time thinking first.
                    if let Some(a) = again {
                        let req = Request { model: r.job.model.clone(), deep: true, prev: String::new(), doubt: Some(a.clone()), pages: pages.clone(), frame: r.frame.clone() };
                        if let Ok(j) = Job::start(req) {
                            job = Some(Running { job: j, fp: r.fp, frame: r.frame, check: Some(a) });
                            send(Msg::Busy(Busy::Checking));
                        }
                    }
                }
                Some(Event::Failed(e)) => {
                    let r = job.take().unwrap();
                    done_fp = r.fp;
                    send(Msg::Busy(Busy::No));
                    if !check {
                        // Keep a failed double-check quiet: the first answer still stands.
                        hold = Some(Instant::now() + Duration::from_secs(60));
                        done_fp.clear();
                        prev.clear();
                        send(Msg::Error(format!("{e}\nTrying again in 1 minute, or press Enter.")));
                    }
                }
                _ => {}
            }
        }
        if job.as_ref().is_some_and(|r| still && !paused && changed(&r.fp, &now_fp)) {
            job = None; // the question moved on, so drop the outdated request
            done_fp.clear();
            send(Msg::Busy(Busy::No));
        }

        let Some(f) = &frame else { continue };
        let ready = still || moving_since.is_some_and(|t| t.elapsed() > Duration::from_secs(10));
        let due = last_start.map_or(true, |t| t.elapsed() >= gap) && hold.map_or(true, |t| Instant::now() >= t);
        let auto = !paused && job.is_none() && ready && due && changed(&done_fp, &now_fp);
        if force.is_none() && !auto {
            continue;
        }
        let deep = force == Some(true);
        let req = Request {
            model: model.clone(),
            deep,
            prev: if force.is_some() || !pages.is_empty() { String::new() } else { prev.clone() },
            doubt: None,
            pages: pages.iter().filter(|p| *p != f).cloned().collect(),
            frame: f.clone(),
        };
        force = None;
        hold = None;
        last_start = Some(Instant::now());
        moving_since = None;
        job = None;
        match Job::start(req) {
            Ok(j) => {
                job = Some(Running { job: j, fp: now_fp.clone(), frame: f.clone(), check: None });
                send(Msg::Busy(Busy::Reading));
            }
            Err(e) => {
                hold = Some(Instant::now() + Duration::from_secs(60));
                send(Msg::Error(format!("{e:#}\nTrying again in 1 minute, or press Enter.")));
            }
        }
    }
}

pub fn spawn(s: Setup, rx: Receiver<Cmd>, tx: Sender<Msg>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        run(s, rx, move |m| {
            let _ = tx.send(m);
            wake();
        })
    });
}
