//! glyphlens: watches one shared monitor and answers the question on it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod capture;
mod icons;
mod ollama;
mod question;
mod shapes;
mod store;
mod watch;

use std::sync::mpsc::channel;
use std::time::Duration;

const HELP: &str = "Usage: glyphlens [--model NAME] [--image FILE] [--check]

  --model   Ollama model to start with (default: the one chosen last, or gemma4:12b-it-qat)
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
    if let Some(f) = store::file() {
        println!("Saved settings and answers: {}", if f.exists() { f.display().to_string() } else { "none yet".into() });
    }
}

fn main() {
    let (mut model, mut image) = (None, None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--check" {
            return check();
        }
        match (a.as_str(), it.next()) {
            ("--model", Some(v)) => model = Some(v),
            ("--image", Some(v)) => image = Some(std::path::absolute(v).unwrap()),
            _ => return println!("{HELP}"),
        }
    }
    let (ctx, crx) = channel();
    let (mtx, mrx) = channel();
    let store = store::Store::open(store::file());
    let model = model.or_else(|| store.get("model")).unwrap_or(ollama::DEFAULT.into());
    let prompt = store.get("prompt").unwrap_or(ollama::SYSTEM.into());
    let pace = store.get("pace").and_then(|s| app::GAPS.iter().position(|g| g.0.to_string() == s)).unwrap_or(0);
    let setup = watch::Setup { image, model: model.clone(), prompt: prompt.clone(), known: store.answers(store::KEEP), gap: Duration::from_secs(app::GAPS[pace].0) };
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
            Ok(Box::new(app::App::new(cc, ctx, mrx, store, model, prompt, pace)))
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
        let a = parse(t).unwrap();
        assert_eq!((a.letters, a.code.as_str(), a.sure), (vec!['A', 'C', 'D'], "def f():\n    # ANSWER: no\n    return 1", Sure::Low));
        let a = parse("QUESTION: q\nCHOICE: -\nANSWER: 42\nWHY: z\nCODE: -\nCONFIDENCE: High").unwrap();
        assert!(a.letters.is_empty() && a.code.is_empty() && a.sure == Sure::High);
        let a = parse("**QUESTION:** q\n**CHOICE:** **B**\n**ANSWER:** 7\n**WHY:** z\n**CODE:** -\n**CONFIDENCE:** Low").unwrap();
        assert_eq!((a.question.as_str(), a.letters, a.answer.as_str(), a.sure), ("q", vec!['B'], "7", Sure::Low));
        // A reply in the model's own style is still shown.
        assert_eq!(parse("It is 42.").unwrap().answer, "It is 42.");
        let a = parse("Use a loop:\n```python\nfor i in x:\n    f(i)\n```").unwrap();
        assert_eq!((a.answer.as_str(), a.code.as_str()), ("Use a loop:", "for i in x:\n    f(i)"));
        assert!(parse("NO_QUESTION").is_none() && parse("**NO_QUESTION**\n").is_none() && parse("QUESTION: NO_QUESTION\nCHOICE: -").is_none());
        let a = parse("QUESTION: Two sums\nCHOICE: -\nANSWER: 1. 4\n2. 9\nWHY: z\nCODE: -\nCONFIDENCE: high").unwrap();
        assert_eq!(a.answer, "1. 4\n2. 9");
    }

    #[test]
    fn compares_questions() {
        use crate::question::*;
        let q = read("**QUESTION:** 3. Which is\n correct?\n**OPTIONS:** A) 1\nB) 2").unwrap();
        assert_eq!((q.show.as_str(), q.full.as_str()), ("3. Which is correct?", "3. Which is correct?\nA) 1 B) 2"));
        assert!(read("NO_QUESTION").is_none() && read("QUESTION: NO_QUESTION\nOPTIONS: -").is_none() && read(" ").is_none());
        assert_eq!(read("QUESTION: 1. Two Sum\nOPTIONS: -").unwrap().full, "1. Two Sum");
        let q = |s: &str| read(&format!("QUESTION: {s}\nOPTIONS: -\nHIGHLIGHTED: no")).unwrap();
        assert_eq!(same(&q("Two  Sum"), "two sum"), Match::Yes);
        // Never taken for the same without a closer look.
        for (a, b) in [("What is 5 + 3?", "What is 5 - 3?"), ("Two Sum", "Two Sum II"), ("Which is correct? A) 1 B) 2", "Which is correct? A) 1 B) 3"), ("Find the maximum depth", "Find the minimum depth")] {
            assert_ne!(same(&q(a), b), Match::Yes, "{a}");
        }
        assert!(matches!(same(&q("1. Two Sum. Return the indices of two numbers"), "Two Sum: return indices of the two numbers"), Match::Near(_)));
        assert_eq!(same(&q("Reverse a linked list"), "What is the capital of France?"), Match::No);
        // One highlighted question isn't the list it is in, but the list still has it.
        let all = "1. What is the capital of France? 2. What is the capital of Italy? 3. Which planet is the largest of them all?";
        let one = read("QUESTION: 2. What is the capital of Italy?\nOPTIONS: -\nHIGHLIGHTED: Yes").unwrap();
        assert!(one.picked && !q(all).picked && one.full == "2. What is the capital of Italy?");
        assert_eq!(same(&one, all), Match::No);
        assert!(holds(all, &one.full) && !holds("4. Who wrote Hamlet?", &one.full));
    }

    #[test]
    fn votes() {
        use crate::question::*;
        let mcq = |l: &str| Answer { letters: l.chars().collect(), ..Default::default() };
        let say = |s: &str| Answer { answer: s.into(), ..Default::default() };
        assert_eq!(vote(&[mcq("B"), mcq("C"), mcq("C")]), Some((1, 2)));
        assert_eq!(vote(&[mcq("AC"), mcq("CA")]), Some((0, 2)));
        assert_eq!(vote(&[mcq("A"), mcq("B"), mcq("C")]), None);
        assert!(agree(&say("Paris"), &say("It is Paris.")) && agree(&say("42"), &say("42 ")));
        for (a, b) in [("valid", "not valid"), ("4", "14"), ("4", "4 or 5"), ("5", "-5"), ("3.5", "35")] {
            assert!(!agree(&say(a), &say(b)), "{a}");
        }
        assert_eq!((verdict("Answer 2", 3), verdict("7", 3)), (Some(1), None));
    }

    #[test]
    fn remembers() {
        use crate::store::Store;
        let dir = std::env::temp_dir().join(format!("glyphlens-test-{}", std::process::id()));
        let open = || Store::open(Some(dir.join("new/glyphlens.db")));
        let a = |q: &str| Answer { question: q.into(), letters: vec!['A', 'C'], code: "x\ny".into(), sure: Sure::High, secs: 1.5, ..Default::default() };
        {
            let s = open();
            assert!(s.get("model").is_none() && s.set("model", Some("a")) && s.set("model", Some("it's")) && s.set("prompt", Some("")));
            s.save(&a("1"), "full 1");
            s.save(&a("2"), "");
        }
        let s = open();
        assert_eq!((s.get("model").as_deref(), s.get("prompt").as_deref()), (Some("it's"), Some("")));
        assert_eq!(s.answers(9), [(a("1"), "full 1".into()), (a("2"), String::new())]);
        assert_eq!(s.answers(1).len(), 1);
        assert!(s.set("model", None) && s.get("model").is_none());
        assert!(s.clear() && s.answers(9).is_empty());
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
        let none = Store::open(None);
        none.save(&a("1"), "");
        assert!(!none.works() && !none.set("model", Some("a")) && none.answers(9).is_empty());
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
