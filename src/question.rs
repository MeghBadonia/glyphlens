//! Recognises questions and decides between several attempts at an answer.
use crate::ollama::Answer;

/// Used to read the screen before anything is solved.
pub const READ: &str = "Copy the question on the screen, exactly as it is written there. Don't answer it.
Code or answers that the user has typed or selected, results, timers and menus are not part of the question.
For a coding problem, copy its title and the first sentence of its description. If there are several questions, look for one that the user has highlighted: its text has a coloured background, as after selecting it with the mouse, or is marked or circled. Copy only that question, in full and with all its options, even if just part of it is highlighted. An option that is ticked or chosen is not a highlight. If no question is highlighted, copy all of them.
Write plain text in these lines:
QUESTION: the question, with its number if it has one
OPTIONS: every answer option, each with its letter; - if there are none
HIGHLIGHTED: yes if you copied only a highlighted question; otherwise no
If nothing on the screen asks a question, reply only NO_QUESTION.";

/// Used when a question looks almost like an earlier one.
pub fn compare(earlier: &str) -> String {
    format!("This question was on the screen earlier:\n\n{earlier}\n\nIs the question on the screen now the same one? Scrolling, and code or answers that the user has typed or selected, make no difference. A different number, or a word or option that changes the meaning, makes it a different question, and so does asking more or fewer questions. Reply only SAME or DIFFERENT.")
}

/// Names the question to solve, as there can be others on the screen.
pub fn solve(q: &Question) -> String {
    format!("\nAnswer only this question, which was copied from the screen. Look it up in the pictures for the exact text and any code, table or figure that belongs to it:\n{}\n", q.full)
}

/// Used when the attempts don't agree.
pub fn judge(q: &Question, tries: &[Answer]) -> String {
    let mut s = solve(q).replace("Answer only this question", "This is the question");
    s.push_str("\nSeveral answers were given to it. Work out which one is correct. Reply only with its number.\n");
    for (i, a) in tries.iter().enumerate() {
        let l: String = a.letters.iter().map(|c| format!("{c} ")).collect();
        s += &format!("\nAnswer {}:\n{l}{}\n{}\n", i + 1, a.answer, a.code);
    }
    s
}

/// The number that a judge chose, as an index.
pub fn verdict(s: &str, n: usize) -> Option<usize> {
    s.split(|c: char| !c.is_ascii_digit()).filter_map(|t| t.parse::<usize>().ok()).filter(|i| (1..=n).contains(i)).last().map(|i| i - 1)
}

/// What the screen asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// For the window.
    pub show: String,
    /// The whole question with its options, for comparing.
    pub full: String,
    /// The user highlighted this one among others.
    pub picked: bool,
}

pub fn read(s: &str) -> Option<Question> {
    let s: String = s.replace("**", "").lines().filter(|l| !l.trim_start().starts_with("```")).collect::<Vec<_>>().join("\n");
    let s = s.trim();
    if s.is_empty() || s.contains("NO_QUESTION") {
        return None;
    }
    let s = s.strip_prefix("QUESTION:").unwrap_or(s);
    let (s, h) = s.split_once("\nHIGHLIGHTED:").unwrap_or((s, ""));
    let picked = h.trim().to_lowercase().starts_with("yes");
    let (q, o) = s.split_once("\nOPTIONS:").unwrap_or((s, ""));
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (q, o) = (flat(q), flat(o));
    if q.is_empty() || q == "-" {
        return None;
    }
    let show = if q.chars().count() > 400 { q.chars().take(400).chain("...".chars()).collect() } else { q.clone() };
    Some(Question { show, full: if o.is_empty() || o == "-" { q } else { format!("{q}\n{o}") }, picked })
}

/// Signs stay, because "5 + 3" and "5 - 3" are different questions.
fn exact(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

#[derive(Debug, PartialEq, PartialOrd)]
pub enum Match {
    No,
    /// Worth a closer look, with how alike they are.
    Near(f32),
    Yes,
}

/// True if the text `all` has the question `one` in it.
pub fn holds(all: &str, one: &str) -> bool {
    let (mut all, one) = (words(all), words(one));
    let found = one.iter().filter(|w| all.iter().position(|x| x == *w).map(|i| all.swap_remove(i)).is_some()).count();
    !one.is_empty() && found as f32 >= one.len() as f32 * 0.9
}

/// Compares the question on screen with an earlier one.
pub fn same(now: &Question, b: &str) -> Match {
    let a = &now.full;
    if exact(a) == exact(b) {
        return Match::Yes;
    }
    let (a, mut b) = (words(a), words(b));
    let (n, m) = (a.len(), b.len());
    let common = a.iter().filter(|w| b.iter().position(|x| x == *w).map(|i| b.swap_remove(i)).is_some()).count() as f32;
    // A part of a longer question counts too, for when some of it is scrolled away. But one that
    // was highlighted is complete, and isn't the whole list it was picked from.
    let whole = 2.0 * common / (n + m).max(1) as f32;
    let part = if n.min(m) >= 4 && !now.picked { common / n.min(m) as f32 * 0.9 } else { 0.0 };
    let like = whole.max(part);
    if like >= 0.6 { Match::Near(like) } else { Match::No }
}

/// Two attempts that come to the same answer.
pub fn agree(a: &Answer, b: &Answer) -> bool {
    if !a.code.is_empty() || !b.code.is_empty() {
        return exact(&a.code) == exact(&b.code);
    }
    if !a.letters.is_empty() || !b.letters.is_empty() {
        let set = |a: &Answer| a.letters.iter().copied().collect::<std::collections::BTreeSet<_>>();
        return set(a) == set(b);
    }
    if exact(&a.answer) == exact(&b.answer) {
        return true;
    }
    // "Paris" and "It is Paris" agree. "Valid" and "not valid" don't, and neither do "4" and "4 or 5".
    let (x, y) = (words(&a.answer), words(&b.answer));
    let (x, y) = if x.len() <= y.len() { (x, y) } else { (y, x) };
    if x.is_empty() || a.answer.contains('-') != b.answer.contains('-') {
        return false;
    }
    let Some(at) = y.windows(x.len()).position(|w| w == x) else { return false };
    let mut extra = y[..at].iter().chain(&y[at + x.len()..]);
    !extra.any(|w| w.chars().any(|c| c.is_ascii_digit()) || matches!(w.as_str(), "not" | "no" | "never" | "or" | "and" | "t" | "false" | "neither" | "none" | "except"))
}

/// The first attempt that at least one other agrees with, and how many agree in all.
pub fn vote(tries: &[Answer]) -> Option<(usize, usize)> {
    let count = |i: usize| tries.iter().filter(|t| agree(&tries[i], t)).count();
    (0..tries.len()).map(|i| (i, count(i))).find(|(_, n)| *n >= 2)
}
