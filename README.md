<div align="center">

<img src="docs/assets/icon.svg" width="96" alt="">

# Glyphlens

**Watches one of your monitors and answers the question on it, in giant letters.**

[Website](https://meghbadonia.github.io/glyphlens/) · [Download](https://github.com/MeghBadonia/glyphlens/releases/latest) · [Report a problem](https://github.com/MeghBadonia/glyphlens/issues)

<img src="docs/assets/demo.gif" width="800" alt="Glyphlens answering a multiple-choice question, a choose-all question and a coding question">

<sub>Demo recorded with sample questions and answers.</sub>

</div>

Put a practice question on one screen and Glyphlens on the other. When the question changes, it reads the new one and shows the answer, sized to fit without scrolling. It uses Google's [Gemma 4](https://ollama.com/library/gemma4) model through [Ollama](https://ollama.com), running on your own computer, so there is no account or API key to set up.

It runs on **Windows, macOS and Linux**. It's a small native app written in Rust, with no Electron, GTK or Qt.

## Features

- **Notices new questions by itself**, about a second after the screen settles.
- **Big answers.** A, B, C and D fill the window. If several options are right, they appear side by side.
- **Coding problems** get a full solution, ready to copy.
- **Double-checks itself.** If Gemma isn't confident, it solves the question again separately, thinking it through first.
- **Long questions.** Add several screens and they are read together.
- **Pause** with one click or the space bar. While paused, no new checks start.
- **History** of the answers since you opened the app.

## Install

### 1. Ollama and Gemma

Install [Ollama](https://ollama.com/download). On Linux:

```bash
curl -fsSL https://ollama.com/install.sh | sh
```

Then download the model. It takes several gigabytes:

```bash
ollama pull gemma4:e4b
```

| Model | Choose it for |
|---|---|
| `gemma4:e2b` | Speed, or a computer with less memory |
| `gemma4:e4b` | The default |
| `gemma4:12b` | Better answers, with a stronger graphics card |

Pull each one you want to switch between. A graphics card or Apple silicon makes answers much faster.

### 2. Glyphlens

| System | Download |
|---|---|
| **Windows 10 and 11** | [Installer](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-windows-x64-setup.exe) · [Portable .exe](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-windows-x64.exe) |
| **Windows on ARM** | [Installer](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-windows-arm64-setup.exe) · [Portable .exe](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-windows-arm64.exe) |
| **macOS 11 or newer** | [.dmg](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-macos.dmg), for Apple silicon and Intel |
| **Fedora** | [.rpm x86_64](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-x86_64.rpm) · [.rpm ARM](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-aarch64.rpm) |
| **Debian 12, Ubuntu 22.04 or newer** | [.deb x86_64](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-amd64.deb) · [.deb ARM](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-arm64.deb) |
| **Arch Linux** | [.pkg.tar.gz](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-archlinux-x86_64.pkg.tar.gz) |
| **Other Linux** | [.tar.gz x86_64](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-linux-x86_64.tar.gz) · [.tar.gz ARM](https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-linux-aarch64.tar.gz) |

**Windows.** The app isn't signed with a paid certificate, so Windows may say it protected your PC. Choose **More info**, then **Run anyway**.

**macOS.** Open the .dmg and drag Glyphlens to Applications. The app isn't signed with a paid Apple account, so macOS blocks the first launch. Go to **System Settings > Privacy & Security** and choose **Open Anyway**. Then allow Glyphlens under **Screen Recording** there, and open it again. You may need to allow it again after an update.

**Fedora**

```bash
sudo dnf install https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-x86_64.rpm
```

**Debian and Ubuntu**

```bash
curl -fLO https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-amd64.deb
sudo apt install ./glyphlens-amd64.deb
```

**Arch Linux**

```bash
curl -fLO https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-archlinux-x86_64.pkg.tar.gz
sudo pacman -U glyphlens-archlinux-x86_64.pkg.tar.gz
```

**Other Linux** with glibc 2.35 or newer. This installs into `~/.local` without root, and tells you if anything is missing:

```bash
curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh
```

You can compare any download with `SHA256SUMS` on the [release page](https://github.com/MeghBadonia/glyphlens/releases/latest).

### Update or remove

To update, install the newer version the same way.

| | Remove |
|---|---|
| Windows | **Settings > Apps > Installed apps** |
| macOS | Move Glyphlens from Applications to the Trash |
| Fedora | `sudo dnf remove glyphlens` |
| Debian, Ubuntu | `sudo apt remove glyphlens` |
| Arch Linux | `sudo pacman -R glyphlens-bin` |
| Install script | `curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh \| sh -s -- --uninstall` |

## Use

1. Open **Glyphlens** from your app menu.
2. Pick the monitor to watch. On Linux, your desktop's share dialog asks; on Windows and macOS, the app does.
3. Keep Glyphlens on your other monitor.

Point at any icon to see its name and shortcut.

| Key | Action |
|---|---|
| <kbd>Space</kbd> or <kbd>P</kbd> | Pause or resume |
| <kbd>Enter</kbd> | Answer now |
| <kbd>D</kbd> | Think harder: the same model reasons before it answers |
| <kbd>A</kbd> / <kbd>X</kbd> | Add this screen as a page / clear pages |
| <kbd>C</kbd> | Copy the answer or code |
| <kbd>←</kbd> <kbd>→</kbd> | Earlier and later answers |
| <kbd>M</kbd> | Change model: `gemma4:e2b`, `gemma4:e4b` or `gemma4:12b` |
| <kbd>T</kbd> | Change pace: instant, every 10 s or every 30 s |
| <kbd>W</kbd> | Choose another screen |
| <kbd>F</kbd> | Full screen |
| <kbd>Q</kbd> | Quit |

Start with another model using `glyphlens --model gemma4:e2b`. Any Ollama model that can read pictures works, such as `gemma4:26b`.

If Ollama runs on another computer or port, set `OLLAMA_HOST`, for example `OLLAMA_HOST=192.168.1.20:11434`. Only plain `http` addresses work.

## Privacy and usage

- When the screen changes, a picture of the **whole shared monitor** goes to Ollama on your own computer. It leaves your computer only if you point `OLLAMA_HOST` at another one, or choose one of Ollama's cloud models.
- Glyphlens has no server and no tracking. It doesn't save your screenshots or answers to disk.
- There are no usage limits, but each answer keeps your graphics card or processor busy. A video playing on the shared screen causes constant work, so pause first.

## Use it fairly

Glyphlens is for practice, study and your own work. Don't use it in exams, graded tests or interviews that don't allow AI help. AI answers can also be wrong, so check anything that matters.

## Build from source

You need a recent stable [Rust](https://rustup.rs) toolchain, plus a C linker: `gcc` on Linux, the Xcode command line tools on macOS, or the Visual Studio C++ build tools on Windows.

```bash
git clone https://github.com/MeghBadonia/glyphlens
cd glyphlens
cargo build --release
./target/release/glyphlens
```

| File | What it does |
|---|---|
| `src/capture/` | Reads the screen: desktop portal and PipeWire on Linux, system capture on Windows and macOS |
| `src/capture.rs` | Spots changes in the picture |
| `src/watch.rs` | Decides when to ask |
| `src/ollama.rs` | Talks to Ollama and reads the reply |
| `src/app.rs`, `src/shapes.rs` | The window, lettering and animations |

GitHub Actions builds every installer on each push. Pushing a tag such as `v0.3.0` publishes them as a release. The scripts are in [`packaging/`](packaging).

## Troubleshooting

- **Not sure what is missing:** on macOS or Linux, run Glyphlens from a terminal with `--check` and it lists what it finds.
- **"Ollama isn't running":** open the Ollama app, or run `ollama serve`.
- **"Isn't downloaded yet":** run the `ollama pull` command it shows.
- **Slow answers:** press <kbd>M</kbd> for a smaller model. The first answer is slowest, because the model has to load.
- **macOS shows only the wallpaper:** allow Glyphlens under **Privacy & Security > Screen Recording**, then open it again.
- **No share dialog on Linux:** check that `xdg-desktop-portal` and your desktop's portal package are installed.
- **"GStreamer is missing":** install GStreamer 1.0 with its base, good and PipeWire plugins. The .rpm, .deb and Arch packages do this for you.
- **Nothing happens on a small change:** press <kbd>Enter</kbd>. Edits of a word or two can be too small to notice.

## Licence

[MIT](LICENSE) © Megh Badonia. The bundled fonts and icons keep their own licences, in [`licenses/`](licenses).

Glyphlens is an independent project, not made or endorsed by Google or Ollama.
