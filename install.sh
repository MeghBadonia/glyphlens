#!/bin/sh
# Installs Glyphlens on Linux for the current user, without root.
#   install:  curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh
#   remove:   curl -fsSL https://raw.githubusercontent.com/MeghBadonia/glyphlens/main/install.sh | sh -s -- --uninstall
set -eu

BASE="${GLYPHLENS_URL:-https://github.com/MeghBadonia/glyphlens/releases/latest/download}"
BIN="$HOME/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"

main() {
    if [ "${1:-}" = "--uninstall" ]; then
        rm -f "$BIN/glyphlens" "$DATA/applications/glyphlens.desktop" "$DATA/icons/hicolor/scalable/apps/glyphlens.svg"
        echo "Glyphlens removed."
        return
    fi
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64) arch=x86_64 ;;
        Linux-aarch64 | Linux-arm64) arch=aarch64 ;;
        Darwin-*) echo "On a Mac, use the .dmg: https://github.com/MeghBadonia/glyphlens/releases/latest" >&2; exit 1 ;;
        *) echo "There is no ready-made build for this computer. See the README to build from source." >&2; exit 1 ;;
    esac
    FILE="glyphlens-linux-$arch.tar.gz"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    echo "Downloading Glyphlens..."
    curl -fsSL "$BASE/$FILE" -o "$tmp/$FILE"
    curl -fsSL "$BASE/SHA256SUMS" -o "$tmp/SHA256SUMS"
    (cd "$tmp" && grep " $FILE\$" SHA256SUMS | sha256sum -c - >/dev/null) || { echo "The download is damaged. Please try again." >&2; exit 1; }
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
