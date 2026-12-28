//! glyphlens: watches one shared monitor and answers the question on it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod capture;
mod icons;
mod ollama;
mod shapes;
mod watch;

use std::sync::mpsc::channel;
use std::time::Duration;

const HELP: &str = "Usage: glyphlens [--model NAME] [--image FILE] [--check]

  --model   Ollama model to start with (default: the one chosen last, or gemma4:e4b)
  --image   watch an image file instead of a monitor, for testing
  --check   print what Glyphlens finds on this computer, for problem reports";

/// Shows a problem that happens before there is a window to show it in.
fn alert(text: &str) {
    eprintln!("{text}");
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(window: isize, text: *const u16, title: *const u16, kind: u32) -> i32;
        }
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (t, c) = (wide(text), wide("Glyphlens"));
        unsafe { MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x10) };
    }
}

fn check() {
    println!("glyphlens {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    ollama::report();
    capture::report();
}

fn main() {
    let (mut model, mut image) = (ollama::chosen().unwrap_or(ollama::DEFAULT.into()), None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--check" {
            return check();
        }
        match (a.as_str(), it.next()) {
            ("--model", Some(v)) => model = v,
            ("--image", Some(v)) => image = Some(std::path::absolute(v).unwrap()),
            _ => return println!("{HELP}"),
        }
    }
    let (ctx, crx) = channel();
    let (mtx, mrx) = channel();
    let setup = watch::Setup { image, model: model.clone(), gap: Duration::from_secs(app::GAPS[0].0) };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/icon-128.png")).unwrap_or_default();
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_title("Glyphlens")
            .with_app_id("glyphlens")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([420.0, 340.0])
            // macOS keeps its frame, hidden, so that edges and corners still resize.
            .with_decorations(cfg!(target_os = "macos"))
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_titlebar_buttons_shown(false)
            .with_title_shown(false),
        ..Default::default()
    };
    let res = eframe::run_native(
        "glyphlens",
        opts,
        Box::new(move |cc| {
            let c = cc.egui_ctx.clone();
            watch::spawn(setup, crx, mtx, move || c.request_repaint());
            Ok(Box::new(app::App::new(cc, ctx, mrx, model, 0)))
        }),
    );
    // The window is gone, so the watcher stops and ends any request still running.
    std::thread::sleep(Duration::from_millis(400));
    if let Err(e) = &res {
        alert(&format!("Glyphlens could not open its window: {e}"));
    }
    std::process::exit(res.is_err() as i32);
}

#[cfg(test)]
mod tests {
    use crate::ollama::*;

    #[test]
    fn parses() {
        let t = "QUESTION: Pick?\nCHOICE: A, C, D\nANSWER: x\nWHY: z\nCODE:\n```python\ndef f():\n    # ANSWER: no\n    return 1\n```\nCONFIDENCE: low";
        let Reply::Answer(a) = parse(t) else { panic!() };
        assert_eq!((a.letters, a.code.as_str(), a.sure), (vec!['A', 'C', 'D'], "def f():\n    # ANSWER: no\n    return 1", Sure::Low));
        let Reply::Answer(a) = parse("QUESTION: q\nCHOICE: -\nANSWER: 42\nWHY: z\nCODE: -\nCONFIDENCE: High") else { panic!() };
        assert!(a.letters.is_empty() && a.code.is_empty() && a.sure == Sure::High);
        let Reply::Answer(a) = parse("**QUESTION:** q\n**CHOICE:** **B**\n**ANSWER:** 7\n**WHY:** z\n**CODE:** -\n**CONFIDENCE:** Low") else { panic!() };
        assert_eq!((a.question.as_str(), a.letters, a.answer.as_str(), a.sure), ("q", vec!['B'], "7", Sure::Low));
        assert_eq!(parse("NO_CHANGE"), Reply::NoChange);
        assert!(partial("NO_QUES").is_none() && partial("QUESTION: a\nCHOI").unwrap().question == "a");
    }

    #[test]
    fn splits_large_screens() {
        let shot = |w, h| {
            let mut b = std::io::Cursor::new(vec![]);
            image::RgbImage::new(w, h).write_to(&mut b, image::ImageFormat::Png).unwrap();
            close_ups(&b.into_inner()).len()
        };
        assert_eq!([shot(1280, 720), shot(1920, 1080), shot(3840, 2160), shot(3440, 1440), shot(1080, 1920)], [0, 4, 4, 6, 4]);
    }

    #[test]
    fn matches_model_names() {
        assert!(same("gemma4", "gemma4:latest") && same("gemma4:e4b", "gemma4:e4b"));
        assert!(!same("gemma4", "gemma4:e4b"));
    }

    #[test]
    fn reads_ollama_host() {
        let at = |v| address(v).unwrap();
        for (v, h, p) in [
            ("", "127.0.0.1", 11434),
            ("0.0.0.0", "127.0.0.1", 11434),
            (":8080", "127.0.0.1", 8080),
            ("pc.local:9000", "pc.local", 9000),
            ("http://10.0.0.2:11434/", "10.0.0.2", 11434),
            ("http://pc.local", "pc.local", 80),
            ("[::1]:11434", "::1", 11434),
            ("::1", "::1", 11434),
        ] {
            assert_eq!(at(v), (h.to_string(), p), "{v}");
        }
        assert!(address("https://example.com").is_err());
    }
}
