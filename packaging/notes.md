Glyphlens now answers with Google's Gemma 4, running on your own computer through Ollama. It no longer uses Claude Code.

Install or update on any Linux with glibc 2.35 or newer, on Intel/AMD or 64-bit ARM:

```bash
curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh
```

The script tells you if anything else is needed.

On Fedora 40 or newer, you can use the package instead, which brings GStreamer with it (for ARM, replace `x86_64` with `aarch64`):

```bash
sudo dnf install https://github.com/MeghBadonia/glyphlens/releases/latest/download/glyphlens-x86_64.rpm
```

**New**
- Answers come from Gemma 4 through Ollama. No account or plan is needed.
- A model picker (press M) with every model in your Ollama that can read pictures. Your choice is remembered.
- Sends close-ups of the screen from 1080p up, so small text stays readable.
- One install script for every distribution, and an .rpm for Fedora. There are no .deb, Arch, Windows or macOS downloads for now. If you installed the .deb or Arch package before, remove it before using the script.

Please [report anything that goes wrong](https://github.com/MeghBadonia/glyphlens/issues).
