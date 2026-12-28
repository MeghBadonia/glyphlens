Glyphlens now answers with Google's Gemma 4, running on your own computer through Ollama. It no longer uses Claude Code.

This release is for Linux only. There are no Windows or macOS downloads for now.

| System | Download |
|---|---|
| Any Linux with glibc 2.35 or newer | `glyphlens-x86_64.AppImage`, or `aarch64` for ARM |
| Fedora | `glyphlens-x86_64.rpm`, or `aarch64` for ARM |
| Debian 12, Ubuntu 22.04 or newer | `glyphlens-amd64.deb`, or `arm64` for ARM |
| openSUSE | `glyphlens-opensuse-x86_64.rpm`, or `aarch64` for ARM |
| Arch Linux | `glyphlens-archlinux-x86_64.pkg.tar.gz`, or `aarch64` for ARM |
| Other Linux, without root | `glyphlens-linux-x86_64.tar.gz`, or `aarch64` for ARM |

**New**
- Answers come from Gemma 4 through Ollama. No account or plan is needed.
- An AppImage with everything needed to read the screen inside.
- Packages for openSUSE, and for Arch Linux on ARM.
- Sends close-ups of the screen from 1080p up, so small text stays readable.

You also need [Ollama](https://ollama.com/download) and a Gemma model: `ollama pull gemma4:e4b`. The [install guide](https://github.com/MeghBadonia/glyphlens#install) has the details. Please [report anything that goes wrong](https://github.com/MeghBadonia/glyphlens/issues).
