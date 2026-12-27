//! Linux: shares one monitor through the desktop portal and PipeWire.
use super::{hush, Begin, Capture, Shared};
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

fn open_portal() -> Result<(Connection, StdFd, u32)> {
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

pub fn begin() -> Result<Begin> {
    let (conn, fd, node) = open_portal()?;
    let raw = fd.as_raw_fd();
    let mut cmd = Command::new("gst-launch-1.0");
    cmd.args(["-q", "pipewiresrc", &format!("fd={raw}"), &format!("path={node}"), "do-timestamp=true", "keepalive-time=1000"])
        .args(["!", "videorate", "drop-only=true", "max-rate=2", "!", "videoconvert"])
        .args(["!", "jpegenc", "quality=93", "!", "fdsink", "fd=1", "sync=false"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hush(&mut cmd);
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(raw, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().context(
        "GStreamer is missing. The README lists the packages to install",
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
    Ok(Begin::Started(Capture { shared, _keep: Box::new(conn) })) // closing the connection ends the share
}

/// Only Windows and macOS use the app's own list of monitors.
pub fn start(_: u32) -> Result<Capture> {
    match begin()? {
        Begin::Started(c) => Ok(c),
        Begin::Choose(_) => bail!("No monitor was shared."),
    }
}

pub fn report() {
    for t in ["gst-launch-1.0", "gst-inspect-1.0"] {
        let ok = Command::new(t).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        println!("{t}: {}", if ok { "found" } else { "missing" });
    }
    for p in ["pipewiresrc", "videorate", "videoconvert", "jpegenc"] {
        let ok = Command::new("gst-inspect-1.0").arg(p).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        println!("GStreamer {p}: {}", if ok { "found" } else { "missing" });
    }
}

/// Splits a stream of back-to-back JPEGs.
fn read_frames(r: impl Read, mut each: impl FnMut(Vec<u8>)) {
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
