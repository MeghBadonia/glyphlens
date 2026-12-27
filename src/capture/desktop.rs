//! Windows and macOS: takes a picture of the chosen monitor twice a second.
use super::{Begin, Capture, Screen, Shared};
use anyhow::{anyhow, bail, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use xcap::{image::codecs::jpeg::JpegEncoder, image::DynamicImage, Monitor};

struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[cfg(target_os = "macos")]
fn allowed() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
    }
    // The second call shows the system's own permission request.
    unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }
}

#[cfg(not(target_os = "macos"))]
fn allowed() -> bool {
    true
}

fn screens() -> Result<Vec<Screen>> {
    let all = Monitor::all().map_err(|e| anyhow!("Could not list the monitors: {e}"))?;
    let mut v: Vec<Screen> = all
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let name = m.friendly_name().or_else(|_| m.name()).unwrap_or_default();
            Some(Screen {
                id: m.id().ok()?,
                name: if name.trim().is_empty() { format!("Monitor {}", i + 1) } else { name },
                size: (m.width().unwrap_or(0), m.height().unwrap_or(0)),
                main: m.is_primary().unwrap_or(false),
            })
        })
        .collect();
    v.sort_by_key(|s| !s.main);
    Ok(v)
}

pub fn begin() -> Result<Begin> {
    if !allowed() {
        bail!("Glyphlens needs permission to see the screen. Open System Settings, Privacy & Security, Screen Recording, turn on Glyphlens, then quit and open it again.");
    }
    let v = screens()?;
    if v.is_empty() {
        bail!("No monitor was found.");
    }
    Ok(Begin::Choose(v))
}

fn find(id: u32) -> Option<Monitor> {
    Monitor::all().ok()?.into_iter().find(|m| m.id().ok() == Some(id))
}

pub fn start(id: u32) -> Result<Capture> {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let (sh, st) = (shared.clone(), stop.clone());
    std::thread::spawn(move || {
        let mut monitor = None;
        let mut last = Vec::new();
        let mut gone = 0;
        while !st.load(Ordering::Relaxed) {
            if monitor.is_none() {
                monitor = find(id);
                gone = if monitor.is_some() { 0 } else { gone + 1 };
                if gone > 10 {
                    sh.lock().unwrap().dead = Some("That monitor is no longer connected.".into());
                    return;
                }
            }
            match monitor.as_ref().map(|m| m.capture_image()) {
                Some(Ok(img)) => {
                    // Unchanged pictures are skipped before the slow part.
                    if *img.as_raw() != last {
                        last = img.as_raw().clone();
                        let mut b = Vec::new();
                        if JpegEncoder::new_with_quality(&mut b, 93).encode_image(&DynamicImage::ImageRgba8(img).into_rgb8()).is_ok() {
                            sh.lock().unwrap().frame = Some(Arc::new(b));
                        }
                    }
                }
                // Capture fails while the computer is locked, so look again later.
                Some(Err(_)) => monitor = None,
                None => {}
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    Ok(Capture { shared, _keep: Box::new(Stop(stop)) })
}

pub fn report() {
    match screens() {
        Err(e) => println!("monitors: {e}"),
        Ok(v) => {
            for s in v {
                let shot = find(s.id).map(|m| m.capture_image());
                let got = match shot {
                    Some(Ok(i)) => format!("captured {}x{}", i.width(), i.height()),
                    Some(Err(e)) => format!("capture failed: {e}"),
                    None => "not found".into(),
                };
                println!("monitor {} \"{}\" {}x{}: {got}", s.id, s.name, s.size.0, s.size.1);
            }
        }
    }
}
