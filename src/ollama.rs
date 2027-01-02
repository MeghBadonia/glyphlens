//! Asks a Gemma model through Ollama, which runs on the user's own computer.
use anyhow::{anyhow, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Used until another model is chosen.
pub const DEFAULT: &str = "gemma4:12b-it-qat";

/// Room for several screens with close-ups, plus thinking. Kept the same for every
/// request, because Ollama reloads the model when it changes.
const CONTEXT: u32 = 16384;
/// Local models can be slow, and the first request also loads the model.
const LIMIT: Duration = Duration::from_secs(600);

/// The system prompt, until the user writes another. Only the layout the window needs. How to solve the question is left to the model.
pub const SYSTEM: &str = "If nothing on the screen asks a question, reply only NO_QUESTION.
Otherwise answer every question you are given. Never refuse or skip one; if you are unsure, give your best answer and a low confidence.
An app shows your reply on screen. Write it as plain text in these lines:
QUESTION: what is asked, in one line; for a coding problem, its title or else its first sentence, copied exactly from the screen
CHOICE: the letter of the right option, or several such as A, C; - if there are no options
ANSWER: your answer, without the option letter; for several questions, every answer on its own line with its number
WHY: the reason, in a sentence or two
CODE: the full code, starting on the next line, if code is asked for; otherwise -
CONFIDENCE: high, medium or low";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sure {
    #[default]
    Unknown,
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub question: String,
    pub letters: Vec<char>,
    pub answer: String,
    pub why: String,
    pub code: String,
    pub sure: Sure,
    pub model: String,
    pub secs: f32,
    pub checked: bool,
}

fn clean(s: &str) -> String {
    s.trim_matches(|c| c == '\n' || c == ' ')
        .replace('\t', "    ")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect()
}

/// The rest of a line that starts with this field name. Small models sometimes write it in bold.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let bare = line.trim_start_matches('*');
    let rest = bare.strip_prefix(name)?;
    Some(if bare.len() < line.len() { rest.trim_start_matches('*') } else { rest })
}

/// Reads a reply. Returns nothing if the model found no question.
pub fn parse(s: &str) -> Option<Answer> {
    let s = s.trim();
    let none = |s: &str| s.trim_matches(|c: char| !c.is_alphanumeric()).starts_with("NO_QUESTION");
    if none(s) {
        return None;
    }
    let mut f: [String; 6] = Default::default();
    let mut cur = None;
    for line in s.lines() {
        let hit = ["QUESTION:", "CHOICE:", "ANSWER:", "WHY:", "CODE:", "CONFIDENCE:"]
            .iter()
            .enumerate()
            .find_map(|(i, k)| field(line, k).map(|r| (i, r)));
        // Fields come in order, so code containing "ANSWER:" stays intact.
        match (hit, cur) {
            (Some((i, rest)), c) if c.map_or(true, |c| i > c) => {
                cur = Some(i);
                f[i].push_str(rest.trim_start());
            }
            (_, Some(c)) => {
                f[c].push('\n');
                f[c].push_str(line);
            }
            _ => {}
        }
    }
    if cur.is_none() {
        // The model wrote in its own style: show it all, with any code in the code panel.
        let (mut text, mut code, mut inside) = (vec![], vec![], false);
        for l in s.lines() {
            if l.trim_start().starts_with("```") {
                inside = !inside;
            } else if inside {
                code.push(l);
            } else {
                text.push(l);
            }
        }
        return Some(Answer { answer: clean(&text.join("\n")), code: clean(&code.join("\n")), ..Default::default() });
    }
    let code: Vec<&str> = f[4].lines().filter(|l| !l.trim_start().starts_with("```")).collect();
    let code = clean(code.join("\n").trim_end()).trim_matches('\n').to_string();
    let mut letters: Vec<char> = f[1]
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() == 1)
        .filter_map(|t| t.chars().next())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    letters.dedup();
    letters.truncate(8);
    let conf = f[5].to_lowercase();
    let sure = match conf.trim() {
        c if c.starts_with("high") => Sure::High,
        c if c.starts_with("med") => Sure::Medium,
        c if c.starts_with("low") => Sure::Low,
        _ => Sure::Unknown,
    };
    if none(&f[0]) {
        return None;
    }
    Some(Answer {
        question: clean(&f[0]).replace('\n', " "),
        letters,
        answer: clean(&f[2]),
        why: clean(&f[3]).replace('\n', " "),
        code: if code == "-" { String::new() } else { code },
        sure,
        ..Default::default()
    })
}

/// Gemma sees each picture at well under a megapixel, so also send sharp close-ups of larger screens.
pub fn close_ups(img: &[u8]) -> Vec<Vec<u8>> {
    let Ok(i) = image::load_from_memory(img) else { return vec![] };
    let (w, h) = (i.width(), i.height());
    if w * h <= 1_100_000 {
        return vec![];
    }
    let i = i.into_rgb8();
    let (cols, rows) = (if w > 2 * h { 3 } else { 2 }, if h > 2 * w { 3 } else { 2 });
    let (tw, th) = (w / cols, h / rows);
    let (ox, oy) = (tw / 12, th / 12); // overlap, so no line is cut in every picture
    let mut out = vec![];
    for r in 0..rows {
        for c in 0..cols {
            let (x, y) = ((c * tw).saturating_sub(ox), (r * th).saturating_sub(oy));
            let t = image::imageops::crop_imm(&i, x, y, (tw + 2 * ox).min(w - x), (th + 2 * oy).min(h - y)).to_image();
            let mut b = Cursor::new(vec![]);
            if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, 90).encode_image(&t).is_ok() {
                out.push(b.into_inner());
            }
        }
    }
    out
}

/// Host and port from OLLAMA_HOST, read the way Ollama itself reads it.
pub fn address(var: &str) -> Result<(String, u16)> {
    let (rest, port) = match var.trim().split_once("://") {
        None => (var.trim(), 11434),
        Some(("http", r)) => (r, 80),
        Some(_) => return Err(anyhow!("OLLAMA_HOST must be a plain http:// address.")),
    };
    let rest = rest.split('/').next().unwrap_or("");
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') || h.ends_with(']') => (h, p.parse().unwrap_or(port)),
        _ => (rest, port),
    };
    // Addresses that mean "listen everywhere" can't be connected to on every system.
    Ok(match host.trim_matches(['[', ']']) {
        "" | "0.0.0.0" => ("127.0.0.1".into(), port),
        "::" => ("::1".into(), port),
        h => (h.into(), port),
    })
}

fn connect() -> Result<TcpStream> {
    let (host, port) = address(&std::env::var("OLLAMA_HOST").unwrap_or_default())?;
    let mut addrs = (host.as_str(), port).to_socket_addrs().map_err(|e| anyhow!("Could not find Ollama at {host}: {e}"))?;
    addrs
        .find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).ok())
        .ok_or_else(|| anyhow!("Ollama isn't running at {host}:{port}. Open the Ollama app, or install it from ollama.com/download."))
}

/// Sends one request and returns the status and the reply. HTTP/1.0 keeps the reply
/// a plain stream of lines that ends when the connection does.
fn send(mut s: &TcpStream, method: &str, path: &str, body: &str) -> std::io::Result<(u16, BufReader<TcpStream>)> {
    // An IP address or "localhost" always passes Ollama's check of the Host header.
    let host = s.peer_addr()?;
    write!(s, "{method} {path} HTTP/1.0\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len())?;
    s.write_all(body.as_bytes())?;
    let mut r = BufReader::new(s.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let status = line.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    while line.trim_end() != "" {
        line.clear();
        r.read_line(&mut line)?;
    }
    Ok((status, r))
}

/// A model that Ollama has ready.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub name: String,
    /// Such as "8.0B", or empty.
    pub params: String,
    pub bytes: u64,
    /// Can read pictures and answer in text, which Glyphlens needs.
    pub usable: bool,
    pub thinks: bool,
    /// Runs on Ollama's servers, so pictures leave this computer.
    pub cloud: bool,
}

fn ask(method: &str, path: &str, body: &str) -> Result<Value> {
    let s = connect()?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut t = String::new();
    let (status, mut r) = send(&s, method, path, body)?;
    r.read_to_string(&mut t)?;
    if status != 200 {
        return Err(anyhow!("Ollama gave an unexpected reply, status {status}."));
    }
    Ok(serde_json::from_str(&t)?)
}

fn model(m: &Value, abilities: &Value) -> Option<Model> {
    let can = |what: &str| abilities.as_array().is_some_and(|a| a.iter().any(|c| c == what));
    Some(Model {
        name: m["name"].as_str()?.into(),
        params: m["details"]["parameter_size"].as_str().unwrap_or("").into(),
        bytes: m["size"].as_u64().unwrap_or(0),
        usable: can("vision") && can("completion"),
        thinks: can("thinking"),
        cloud: m["remote_host"].as_str().is_some_and(|h| !h.is_empty()),
    })
}

/// Every model Ollama has, by name.
pub fn models() -> Result<Vec<Model>> {
    let v = ask("GET", "/api/tags", "")?;
    let mut out: Vec<Model> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            if m["capabilities"].is_array() {
                return model(m, &m["capabilities"]);
            }
            // Older versions of Ollama only tell what a model can do when asked about it.
            let more = ask("POST", "/api/show", &json!({"model": m["name"]}).to_string()).unwrap_or_default();
            model(m, &more["capabilities"])
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// True if both names mean the same model: Ollama reads "gemma4" as "gemma4:latest".
pub fn same(a: &str, b: &str) -> bool {
    a.strip_suffix(":latest").unwrap_or(a) == b.strip_suffix(":latest").unwrap_or(b)
}

/// Prints whether Ollama answers and which models it has, for --check.
pub fn report() {
    match models() {
        Ok(v) if v.is_empty() => println!("Ollama: running, no models. Run: ollama pull {DEFAULT}"),
        Ok(v) => {
            println!("Ollama: running");
            for m in v {
                println!("Model {}: {}", m.name, if m.usable { "can be used" } else { "can't read pictures" });
            }
        }
        Err(e) => println!("Ollama: not ready. {e}"),
    }
}

fn explain(error: &str, model: &str) -> String {
    if error.contains("not found") {
        return format!("{model} isn't downloaded. Press M to choose another model, or run this in a terminal: ollama pull {model}");
    }
    format!("Ollama: {}", clean(error))
}

pub struct Request {
    pub model: String,
    /// The system prompt. Empty sends none.
    pub prompt: String,
    /// Let the model think before it answers.
    pub deep: bool,
    /// Attempts with different seeds are independent. None gives the steadiest reply, for reading.
    pub seed: Option<u32>,
    /// Added after the pictures.
    pub note: String,
    pub pages: Vec<Arc<Vec<u8>>>,
    pub frame: Arc<Vec<u8>>,
}

pub enum Event {
    /// The whole reply, which may be empty.
    Done(String),
    Failed(String),
}

pub struct Job {
    conn: Arc<Mutex<TcpStream>>,
    lines: Receiver<String>,
    text: String,
    started: Instant,
    model: String,
}

impl Drop for Job {
    fn drop(&mut self) {
        // Ollama stops working on a request when its connection closes.
        if let Ok(c) = self.conn.lock() {
            let _ = c.shutdown(Shutdown::Both);
        }
    }
}

/// Every request stands alone: nothing from earlier questions or answers goes in, so an
/// old mistake can't lead to a new one.
fn body(r: &Request) -> Value {
    let mut images = vec![];
    let mut t = String::new();
    let mut add = |name: String, img: &[u8]| {
        let near = close_ups(img);
        t += &format!("Picture {} is {name}.", images.len() + 1);
        if !near.is_empty() {
            t += &format!(" Pictures {} to {} are close-ups of it, with sharper text.", images.len() + 2, images.len() + 1 + near.len());
        }
        t.push('\n');
        for i in std::iter::once(img).chain(near.iter().map(|n| n.as_slice())) {
            images.push(base64::engine::general_purpose::STANDARD.encode(i));
        }
    };
    for (i, p) in r.pages.iter().enumerate() {
        add(format!("page {} of the same question", i + 1), p);
    }
    add("the current screen".into(), &r.frame);
    t += &r.note;
    let mut messages = vec![json!({"role": "user", "content": t, "images": images})];
    if !r.prompt.trim().is_empty() {
        messages.insert(0, json!({"role": "system", "content": r.prompt}));
    }
    json!({
        "model": r.model,
        "messages": messages,
        "stream": true,
        "think": r.deep,
        "keep_alive": "15m",
        "options": {"num_ctx": CONTEXT, "num_predict": CONTEXT / 2, "temperature": if r.seed.is_some() { 0.4 } else { 0.0 }, "seed": r.seed.unwrap_or(0)},
    })
}

impl Job {
    pub fn start(r: Request) -> Result<Job> {
        let conn = Arc::new(Mutex::new(connect()?));
        let (tx, lines) = channel();
        let (model, shared) = (r.model.clone(), conn.clone());
        std::thread::spawn(move || {
            let fail = |e: String| drop(tx.send(json!({"error": e}).to_string()));
            let mut b = body(&r);
            loop {
                let s = shared.lock().unwrap().try_clone();
                let (status, mut reply) = match s.and_then(|s| send(&s, "POST", "/api/chat", &b.to_string())) {
                    Ok(x) => x,
                    Err(e) => return fail(format!("the connection was lost ({e})")),
                };
                if status != 200 {
                    let mut t = String::new();
                    let _ = reply.read_to_string(&mut t);
                    // Models that can't think still get to answer.
                    if b["think"] == true && t.contains("does not support thinking") {
                        b["think"] = false.into();
                        match connect() {
                            Ok(c) => *shared.lock().unwrap() = c,
                            Err(e) => return fail(e.to_string()),
                        }
                        continue;
                    }
                    let e = serde_json::from_str::<Value>(&t).ok().and_then(|v| v["error"].as_str().map(String::from));
                    return fail(e.unwrap_or_else(|| format!("unexpected reply, status {status}")));
                }
                for l in reply.lines().map_while(Result::ok) {
                    if tx.send(l).is_err() {
                        return;
                    }
                }
                return;
            }
        });
        Ok(Job { conn, lines, text: String::new(), started: Instant::now(), model })
    }

    pub fn poll(&mut self) -> Option<Event> {
        loop {
            let line = match self.lines.try_recv() {
                Ok(l) => l,
                Err(TryRecvError::Empty) => break,
                Err(_) => return Some(Event::Failed("Ollama stopped before the answer was finished.".into())),
            };
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(e) = v["error"].as_str() {
                return Some(Event::Failed(explain(e, &self.model)));
            }
            if let Some(t) = v["message"]["content"].as_str() {
                self.text.push_str(t);
            }
            if v["done"] == true {
                return Some(Event::Done(std::mem::take(&mut self.text)));
            }
        }
        if self.started.elapsed() > LIMIT {
            return Some(Event::Failed(format!("{} took longer than {} minutes. Press M to choose a smaller model.", self.model, LIMIT.as_secs() / 60)));
        }
        None
    }
}
