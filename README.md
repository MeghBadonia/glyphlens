<div align="center">

<img src="docs/assets/icon.svg" width="96" alt="">

# Glyphlens

**Watches one of your monitors and answers the question on it, in giant letters.**

[Website](https://meghbadonia.github.io/glyphlens/) · [Download](https://github.com/MeghBadonia/glyphlens/releases/latest) · [Report a problem](https://github.com/MeghBadonia/glyphlens/issues)

<img src="docs/assets/demo.gif" width="800" alt="Glyphlens answering a multiple-choice question, a choose-all question and a coding question">

<sub>Demo recorded with sample questions and answers.</sub>

</div>

Put a practice question on one screen and Glyphlens on the other. When the question changes, it reads the new one and shows the answer, sized to fit without scrolling. It uses Google's [Gemma 4](https://ollama.com/library/gemma4) model through [Ollama](https://ollama.com), running on your own computer, so there is no account or API key to set up.

It runs on **Linux**, on Intel/AMD and ARM computers. It's a small native app written in Rust, with no Electron, GTK or Qt.

## Features

- **Notices new questions by itself**, about a second after the screen settles.
- **Big answers.** A, B, C and D fill the window. If several options are right, they appear side by side.
- **Coding problems** get a full solution, ready to copy.
- **Double-checks itself.** Each new question is solved up to three times from scratch, and the answer that wins the vote is shown.
- **Long questions.** Add several screens and they are read together.
- **Pause** with one click or the space bar. While paused, no new checks start.
- **History** of your last 200 answers, kept when you close the app.

## Install

### 1. Ollama and Gemma

Install [Ollama](https://ollama.com/download). On Linux:

```bash
curl -fsSL https://ollama.com/install.sh | sh
```

Then download the model. It is about 7 GB:

```bash
ollama pull gemma4:12b-it-qat
```

| Model | Choose it for |
|---|---|
| `gemma4:e2b` | Speed, or a computer with less memory |
| `gemma4:e4b` | Something in between |
| `gemma4:12b-it-qat` | The best answers of the three. The default, and it runs best on a graphics card with about 10 GB of memory or more |

Pull each one you want to switch between, then press <kbd>M</kbd> in the app to choose. A graphics card makes answers much faster.

### 2. Glyphlens

For any Linux with glibc 2.35 or newer, such as Fedora 36, Debian 12, Ubuntu 22.04 or Arch, on Intel/AMD or 64-bit ARM:

```bash
curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh
```

It installs one program into `~/.local/bin`, without root, and adds it to your app menu. If anything else is needed, such as GStreamer for screen capture, it shows the command to install it.

**Fedora package.** On Fedora 40 or newer, you can install the .rpm instead, which brings GStreamer with it. For ARM, replace `x86_64` with `aarch64`. Use either the script or the package, not both.

```bash
sudo dnf install https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-x86_64.rpm
```

### Update or remove

To update, run the same command again. To remove:

```bash
curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh -s -- --uninstall
```

If you used the .rpm, run the `dnf` command again to update, or `sudo dnf remove glyphlens` to remove it. If you installed an older version as a .deb or Arch package, remove that with your package manager before using the script.

## Use

1. Open **Glyphlens** from your app menu.
2. Pick the monitor to watch. Your desktop's share dialog asks.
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
| <kbd>M</kbd> | Choose a model from the ones in your Ollama |
| <kbd>S</kbd> | Edit the system prompt |
| <kbd>T</kbd> | Change pace: instant, every 10 s or every 30 s |
| <kbd>W</kbd> | Choose another screen |
| <kbd>F</kbd> | Full screen |
| <kbd>Q</kbd> | Quit |

Each question goes to the model on its own, with nothing from earlier questions or answers, and the app only tells it to answer every question and how to lay out the reply. Screens with no question are ignored. 

**Several questions on one screen?** They are all answered together. To get just one, highlight its text with the mouse. The answer stays after the highlight is gone, until you highlight another question or move on. Press <kbd>Enter</kbd> with nothing highlighted to answer them all again.

How an answer is made:

1. The model copies the question and its options from the screen, without solving anything.
2. If that question was answered before, the saved answer is shown again and nothing is solved. So the answer stays the same while you type code, select an option or come back later.
3. If it is new, it is solved up to three times, each time from scratch. Two matching answers settle it. The third attempt thinks first. If the attempts still differ, as code usually does, the model picks the best one.

The bars show the vote: three when every attempt agreed, two when most did or the model picked between versions of code, one when it had to choose between different answers. Press <kbd>Enter</kbd> or <kbd>D</kbd> to solve a question again. The new answer is then the remembered one, and <kbd>←</kbd> still shows the old one.

To change what it is told, press <kbd>S</kbd> and edit the system prompt. Your version is saved, and **Use default** brings the original back.

The model picker lists every model in your Ollama that can read pictures, from Google or anyone else. Glyphlens remembers your choice. To add one, run `ollama pull` with its name, and it shows up in the list within a few seconds. You can also start with one using `glyphlens --model gemma4:e2b`.

If Ollama runs on another computer or port, set `OLLAMA_HOST`, for example `OLLAMA_HOST=192.168.1.20:11434`. Only plain `http` addresses work.

## Privacy and usage

- When the screen changes, a picture of the **whole shared monitor** goes to Ollama on your own computer. It leaves your computer only if you point `OLLAMA_HOST` at another one, or choose one of Ollama's cloud models.
- Glyphlens has no server and no tracking. It never saves your screenshots.
- Your settings and last 1,000 answers are saved in a small database on your computer, `~/.local/share/glyphlens/glyphlens.db`. To delete the answers, press <kbd>S</kbd>, then **Delete all answers**.
- There are no usage limits, but each answer keeps your graphics card or processor busy. A video playing on the shared screen causes constant work, so pause first.

## Use it fairly

Glyphlens is for practice, study and your own work. Don't use it in exams, graded tests or interviews that don't allow AI help. AI answers can also be wrong, so check anything that matters.

## Build from source

You need a recent stable [Rust](https://rustup.rs) toolchain, plus `gcc` as the linker.

```bash
git clone https://github.com/MeghBadonia/glyphlens
cd glyphlens
cargo build --release
./target/release/glyphlens
```

| File | What it does |
|---|---|
| `src/capture/` | Reads the screen: desktop portal and PipeWire |
| `src/capture.rs` | Spots changes in the picture |
| `src/watch.rs` | Decides when to ask |
| `src/question.rs` | Recognises questions and counts the votes |
| `src/store.rs` | Saves settings and answers |
| `src/ollama.rs` | Talks to Ollama and reads the reply |
| `src/app.rs`, `src/shapes.rs` | The window, lettering and animations |

GitHub Actions builds the program on each push. Pushing a tag such as `v0.5.1` publishes it as a release. The scripts are in [`packaging/`](packaging).

## Troubleshooting

- **Not sure what is missing:** run Glyphlens from a terminal with `--check` and it lists what it finds.
- **"Ollama isn't running":** open the Ollama app, or run `ollama serve`.
- **"Isn't downloaded yet":** run the `ollama pull` command it shows.
- **Slow answers:** press <kbd>M</kbd> and choose a smaller model. The first answer is slowest, because the model has to load.
- **No share dialog on Linux:** check that `xdg-desktop-portal` and your desktop's portal package are installed.
- **"GStreamer is missing":** install GStreamer 1.0 with its base, good and PipeWire plugins. The install script shows the command for your system.
- **Nothing happens on a small change:** press <kbd>Enter</kbd>. Edits of a word or two can be too small to notice.

## Licence

[MIT](LICENSE) © Megh Badonia. The bundled fonts and icons keep their own licences, in [`licenses/`](licenses).

Glyphlens is an independent project, not made or endorsed by Google or Ollama.
