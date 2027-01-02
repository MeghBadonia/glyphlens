//! Keeps the newest picture of the watched monitor, and spots changes in it.
use anyhow::Result;
use std::process::Command;
use std::sync::{Arc, Mutex};

#[cfg(not(target_os = "linux"))]
mod desktop;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
pub use desktop::{begin, report, start};
#[cfg(target_os = "linux")]
pub use linux::{begin, report, start};

#[derive(Default)]
pub struct Shared {
    pub frame: Option<Arc<Vec<u8>>>,
    pub dead: Option<String>,
}

pub struct Capture {
    pub shared: Arc<Mutex<Shared>>,
    /// Dropping this ends the capture.
    _keep: Box<dyn std::any::Any>,
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub id: u32,
    pub name: String,
    pub size: (u32, u32),
    pub main: bool,
}

/// Linux desktops show their own share dialog; elsewhere the app asks which monitor.
pub enum Begin {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Started(Capture),
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Choose(Vec<Screen>),
}

/// Keeps a helper program out of sight, and on Linux stops it when this app stops.
pub fn hush(cmd: &mut Command) {
    #[cfg(target_os = "linux")]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = cmd;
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
    differs(a, b) >= 20
}

/// True when much of the screen differs, as when another page opens.
pub fn replaced(a: &[i32], b: &[i32]) -> bool {
    differs(a, b) >= GW * GH / 7
}

fn differs(a: &[i32], b: &[i32]) -> usize {
    if a.len() != b.len() {
        return usize::MAX;
    }
    a.iter().zip(b).filter(|(x, y)| (*x - *y).abs() > 8).count()
}
