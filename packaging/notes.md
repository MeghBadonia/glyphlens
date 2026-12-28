Glyphlens now answers with Gemma, running on your own computer through Ollama. It no longer uses Claude Code.

| System | Download |
|---|---|
| Windows 10 and 11 | `glyphlens-windows-x64-setup.exe` |
| Windows on ARM | `glyphlens-windows-arm64-setup.exe` |
| macOS 11 or newer, Apple silicon and Intel | `glyphlens-macos.dmg` |
| Fedora | `glyphlens-x86_64.rpm`, or `aarch64` for ARM |
| Debian 12, Ubuntu 22.04 or newer | `glyphlens-amd64.deb`, or `arm64` for ARM |
| Arch Linux | `glyphlens-archlinux-x86_64.pkg.tar.gz` |
| Other Linux | `glyphlens-linux-x86_64.tar.gz`, or `aarch64` for ARM |

The Windows files without `setup` in the name run without installing.

**New**
- Windows and macOS versions, with a screen for picking the monitor to watch.
- Packages for Debian, Ubuntu, Arch Linux and ARM computers.
- Works on older Linux systems, from glibc 2.35.
- Answers come from Google's Gemma 4 through Ollama. No account or plan is needed.
- Sends close-ups of the screen from 1080p up, so small text stays readable.

The Windows and Mac apps aren't signed with a paid certificate, so both systems warn you the first time. The [install guide](https://github.com/MeghBadonia/glyphlens#install) shows what to choose. You also need [Ollama](https://ollama.com/download) and a Gemma model: `ollama pull gemma4:e4b`.

The Windows and Mac versions are new and have only been tested on build machines. Please [report anything that goes wrong](https://github.com/MeghBadonia/glyphlens/issues).
