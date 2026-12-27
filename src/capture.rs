//! Shares one monitor through the desktop portal and keeps its newest frame.
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::fd::{AsRawFd, OwnedFd as StdFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, OwnedValue, Value};

type Opts<'a> = HashMap<&'a str, Value<'a>>;
const IFACE: &str = "org.freedesktop.portal.ScreenCast";

#[derive(Default)]
pub struct Shared {
    pub frame: Option<Arc<Vec<u8>>>,
    pub dead: Option<String>,
}

pub struct Capture {
    pub shared: Arc<Mutex<Shared>>,
    _conn: Connection, // closing it ends the screen share
}

/// Makes a child process stop when this app stops, even after a crash.
pub fn die_with_parent(cmd: &mut Command) {
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
}

struct Portal<'a> {
    proxy: Proxy<'a>,
    signals: MessageIterator,
    n: u32,
}

impl Portal<'_> {
    fn token(&mut self) -> Value<'static> {
        self.n += 1;
        Value::from(format!("glyphlens{}_{}", std::process::id(), self.n))
    }

    fn response(&mut self, path: OwnedObjectPath) -> Result<HashMap<String, OwnedValue>> {
        for msg in self.signals.by_ref() {
            let msg = msg?;
            if msg.header().path().map(|p| p.as_str()) != Some(path.as_str()) {
                continue;
            }
            let (code, res): (u32, HashMap<String, OwnedValue>) = msg.body().deserialize()?;
            if code != 0 {
                bail!("Screen sharing was cancelled.");
            }
            return Ok(res);
        }
        bail!("The desktop closed the connection.")
    }
}

pub fn open_portal() -> Result<(Connection, StdFd, u32)> {
    let conn = Connection::session().context("no desktop session found")?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .build();
    let signals = MessageIterator::for_match_rule(rule, &conn, Some(64))?;
    let proxy = Proxy::new(&conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", IFACE)?;
    let mut p = Portal { proxy, signals, n: 0 };

    let o: Opts = HashMap::from([("handle_token", p.token()), ("session_handle_token", p.token())]);
    let path: OwnedObjectPath = p.proxy.call("CreateSession", &(o,))?;
    let res = p.response(path)?;
    let handle: String = res.get("session_handle").ok_or_else(|| anyhow!("no session handle"))?.try_clone()?.try_into()?;
    let session = ObjectPath::try_from(handle)?;

    let o: Opts = HashMap::from([("handle_token", p.token()), ("types", 1u32.into()), ("multiple", false.into())]);
    let path: OwnedObjectPath = p.proxy.call("SelectSources", &(&session, o))?;
    p.response(path)?;

    let o: Opts = HashMap::from([("handle_token", p.token())]);
    let path: OwnedObjectPath = p.proxy.call("Start", &(&session, "", o))?;
    let res = p.response(path)?;
    let streams: Vec<(u32, HashMap<String, OwnedValue>)> =
        res.get("streams").ok_or_else(|| anyhow!("no stream"))?.try_clone()?.try_into()?;
    let node = streams.first().ok_or_else(|| anyhow!("no monitor was shared"))?.0;

    let fd: OwnedFd = p.proxy.call("OpenPipeWireRemote", &(&session, Opts::new()))?;
    drop(p);
    Ok((conn, fd.into(), node))
}

pub fn start() -> Result<Capture> {
    let (conn, fd, node) = open_portal()?;
    let raw = fd.as_raw_fd();
    let mut cmd = Command::new("gst-launch-1.0");
    cmd.args(["-q", "pipewiresrc", &format!("fd={raw}"), &format!("path={node}"), "do-timestamp=true", "keepalive-time=1000"])
        .args(["!", "videorate", "drop-only=true", "max-rate=2", "!", "videoconvert"])
        .args(["!", "jpegenc", "quality=93", "!", "fdsink", "fd=1", "sync=false"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    die_with_parent(&mut cmd);
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(raw, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().context(
        "GStreamer is missing. Run: sudo dnf install gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good pipewire-gstreamer",
    )?;
    drop(fd);
    let out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let errs = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let shared = Arc::new(Mutex::new(Shared::default()));
    let sh = shared.clone();
    std::thread::spawn(move || {
        read_frames(out, |f| sh.lock().unwrap().frame = Some(Arc::new(f)));
        let _ = child.wait();
        let s = errs.join().unwrap_or_default();
        sh.lock().unwrap().dead = Some(format!("Screen capture stopped. {}", s.trim()));
    });
    Ok(Capture { shared, _conn: conn })
}

/// Splits a stream of back-to-back JPEGs.
pub fn read_frames(r: impl Read, mut each: impl FnMut(Vec<u8>)) {
    let mut r = BufReader::with_capacity(1 << 20, r);
    let mut buf = Vec::new();
    while matches!(r.read_until(0xD9, &mut buf), Ok(n) if n > 0) {
        if buf.ends_with(&[0xFF, 0xD9]) {
            let f = std::mem::take(&mut buf);
            if f.starts_with(&[0xFF, 0xD8]) {
                each(f);
            }
        }
    }
}

const GW: usize = 160;
const GH: usize = 90;

pub fn fingerprint(b: &[u8]) -> Result<Vec<i32>> {
    let img = image::load_from_memory(b)?.into_luma8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (mut sum, mut n) = (vec![0i32; GW * GH], vec![0i32; GW * GH]);
    for (y, row) in img.as_raw().chunks_exact(w).enumerate() {
        let base = y * GH / h * GW;
        for (x, v) in row.iter().enumerate() {
            let i = base + x * GW / w;
            sum[i] += *v as i32;
            n[i] += 1;
        }
    }
    Ok(sum.iter().zip(n).map(|(s, n)| s / n.max(1)).collect())
}

/// True when more than a clock- or cursor-sized area differs.
pub fn changed(a: &[i32], b: &[i32]) -> bool {
    a.len() != b.len() || a.iter().zip(b).filter(|(x, y)| (*x - *y).abs() > 8).count() >= 20
}
