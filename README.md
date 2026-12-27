<div align="center">

<img src="docs/assets/icon.svg" width="96" alt="">

# Glyphlens

**Watches one of your monitors and answers the question on it, in giant letters.**

[Website](https://meghbadonia.github.io/glyphlens/) · [Download](https://github.com/MeghBadonia/glyphlens/releases/latest) · [Report a problem](https://github.com/MeghBadonia/glyphlens/issues)

<img src="docs/assets/demo.gif" width="800" alt="Glyphlens answering a multiple-choice question, a choose-all question and a coding question">

<sub>Demo recorded with sample questions and answers.</sub>

</div>

Put a practice question on one screen and Glyphlens on the other. When the question changes, it reads the new one and shows the answer, sized to fit without scrolling. It uses [Claude](https://claude.com) through your own Claude plan, so there is no API key to set up.

It's a small native Linux app written in Rust: one file of about 6.5 MB, with no Electron, GTK or Qt.

## Features

- **Notices new questions by itself**, about a second after the screen settles.
- **Big answers.** A, B, C and D fill the window. If several options are right, they appear side by side.
- **Coding problems** get a full solution, ready to copy.
- **Double-checks itself.** If Claude isn't confident, Claude Opus solves the question again separately.
- **Long questions.** Add several screens and they are read together.
- **Pause** with one click or the space bar. While paused, no new checks start.
- **History** of the answers since you opened the app.

## Install

You need 64-bit Intel or AMD Linux, and a Claude plan that includes Claude Code.

### 1. Claude Code

Skip this if `claude` already works in your terminal.

```bash
curl -fsSL https://claude.ai/install.sh | bash
claude        # sign in, then type /exit
```

### 2. Glyphlens

**Fedora 40 or newer** (also installs what screen capture needs):

```bash
sudo dnf install https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-x86_64.rpm
```

**Other distributions** with glibc 2.39 or newer, such as Ubuntu 24.04:

```bash
curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh
```

This installs into `~/.local` without root, and tells you if anything is missing. You need GStreamer 1.0 with its base, good and PipeWire plugins. On Ubuntu:

```bash
sudo apt install gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-pipewire
```

### Update or remove

| | Fedora package | Install script |
|---|---|---|
| Update | Run the install command again | Run the install command again |
| Remove | `sudo dnf remove glyphlens` | `curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh \| sh -s -- --uninstall` |

## Use

1. Open **Glyphlens** from your app menu, or run `glyphlens`.
2. Pick the monitor to watch in the share dialog.
3. Keep Glyphlens on your other monitor.

Point at any icon to see its name and shortcut.

| Key | Action |
|---|---|
| <kbd>Space</kbd> or <kbd>P</kbd> | Pause or resume |
| <kbd>Enter</kbd> | Answer now |
| <kbd>D</kbd> | Think harder, with Claude Opus |
| <kbd>A</kbd> / <kbd>X</kbd> | Add this screen as a page / clear pages |
| <kbd>C</kbd> | Copy the answer or code |
| <kbd>←</kbd> <kbd>→</kbd> | Earlier and later answers |
| <kbd>M</kbd> | Change model: Haiku, Sonnet or Opus |
| <kbd>T</kbd> | Change pace: instant, every 10 s or every 30 s |
| <kbd>W</kbd> | Choose another screen |
| <kbd>F</kbd> | Full screen |
| <kbd>Q</kbd> | Quit |

Start with another model using `glyphlens --model haiku`.

## Privacy and usage

- When the screen changes, a picture of the **whole shared monitor** is sent to Claude. Keep private things off it, or pause.
- Glyphlens has no server and no tracking. It doesn't save your screenshots or answers to disk.
- Answers count towards your Claude plan's limits. A video playing on the shared screen uses them faster, so pause first.

## Use it fairly

Glyphlens is for practice, study and your own work. Don't use it in exams, graded tests or interviews that don't allow AI help. AI answers can also be wrong, so check anything that matters.

## Build from source

You need a recent stable [Rust](https://rustup.rs) toolchain and a C linker (`sudo dnf install gcc`).

```bash
git clone https://github.com/MeghBadonia/glyphlens
cd glyphlens
cargo build --release
./target/release/glyphlens
```

| File | What it does |
|---|---|
| `src/capture.rs` | Shares the screen through the desktop portal and PipeWire, and spots changes |
| `src/watch.rs` | Decides when to ask |
| `src/claude.rs` | Talks to Claude Code and reads the reply |
| `src/app.rs`, `src/shapes.rs` | The window, lettering and animations |

`./packaging/build.sh` makes the release files. Pushing a tag such as `v0.2.0` publishes a release.

## Troubleshooting

- **"Hit a snag" about signing in:** run `claude` in a terminal and type `/login`.
- **No share dialog:** check that `xdg-desktop-portal` and your desktop's portal package are installed.
- **"GStreamer is missing":** install the packages listed above.
- **Nothing happens on a small change:** press <kbd>Enter</kbd>. Edits of a word or two can be too small to notice.

## Licence

[MIT](LICENSE) © Megh Badonia. The bundled fonts and icons keep their own licences, in [`licenses/`](licenses).

Glyphlens is an independent project, not made or endorsed by Anthropic.
