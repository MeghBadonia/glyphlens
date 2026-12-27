#!/bin/sh
# Installs Glyphlens for the current user, without root.
#   install:  curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh
#   remove:   curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh -s -- --uninstall
set -eu

BASE="${GLYPHLENS_URL:-https://github.com/MeghBadonia/glyphlens/releases/latest/download}"
FILE="glyphlens-linux-x86_64.tar.gz"
BIN="$HOME/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"

main() {
    if [ "${1:-}" = "--uninstall" ]; then
        rm -f "$BIN/glyphlens" "$DATA/applications/glyphlens.desktop" "$DATA/icons/hicolor/scalable/apps/glyphlens.svg"
        echo "Glyphlens removed."
        return
    fi
    if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
        echo "Ready-made builds are for 64-bit Intel/AMD Linux only. See the README to build from source." >&2
        exit 1
    fi
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    echo "Downloading Glyphlens..."
    curl -fsSL "$BASE/$FILE" -o "$tmp/$FILE"
    curl -fsSL "$BASE/$FILE.sha256" -o "$tmp/$FILE.sha256"
    (cd "$tmp" && sha256sum -c "$FILE.sha256" >/dev/null) || { echo "The download is damaged. Please try again." >&2; exit 1; }
    tar xzf "$tmp/$FILE" -C "$tmp"
    install -Dm755 "$tmp/glyphlens/glyphlens" "$BIN/glyphlens"
    install -Dm644 "$tmp/glyphlens/glyphlens.svg" "$DATA/icons/hicolor/scalable/apps/glyphlens.svg"
    mkdir -p "$DATA/applications"
    sed "s|^Exec=.*|Exec=\"$BIN/glyphlens\"|" "$tmp/glyphlens/glyphlens.desktop" > "$DATA/applications/glyphlens.desktop"
    echo "Installed. Open Glyphlens from your app menu, or run: glyphlens"

    if ! command -v gst-launch-1.0 >/dev/null 2>&1 || ! gst-inspect-1.0 pipewiresrc >/dev/null 2>&1; then
        echo
        echo "Still needed for screen capture:"
        if command -v dnf >/dev/null 2>&1; then
            echo "  sudo dnf install gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good pipewire-gstreamer"
        else
            echo "  GStreamer 1.0, its base and good plugins, and the PipeWire plugin"
        fi
    fi
    if ! command -v claude >/dev/null 2>&1 && [ ! -x "$BIN/claude" ]; then
        echo
        echo "Still needed to get answers: Claude Code, signed in with your Claude plan"
        echo "  curl -fsSL https://claude.ai/install.sh | bash"
    fi
}

main "$@"
