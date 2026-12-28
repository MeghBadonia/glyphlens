#!/bin/sh
# Checks that the GStreamer inside an unpacked AppImage really reads frames from PipeWire.
#   dbus-run-session packaging/test/capture.sh target/appimage/AppDir
# Needs: pipewire pipewire-bin, 1.0 or newer. With 0.3.48, the test source never sends a frame.
set -eu
gst=$(readlink -f "$1")/usr/lib/glyphlens/gst
tmp=$(mktemp -d)
export XDG_RUNTIME_DIR="$tmp" XDG_CONFIG_HOME="$tmp" XDG_CACHE_HOME="$tmp"
mkdir -p "$tmp/pipewire/pipewire.conf.d"
cat > "$tmp/pipewire/pipewire.conf.d/test.conf" <<'C'
context.spa-libs = { videotestsrc = videotestsrc/libspa-videotestsrc }
context.objects = [ { factory = spa-node-factory args = { factory.name = videotestsrc node.name = shot media.class = Video/Source node.driver = true priority.driver = 2000 } } ]
C
pipewire > "$tmp/log" 2>&1 & server=$!
trap 'kill $server; rm -rf "$tmp"' EXIT
sleep 3
node=$(pw-cli ls Node | awk '$1 == "id" { id = $2 + 0 } /node.name = "shot"/ { print id }')
# The same pipeline as src/capture/linux.rs.
timeout 10 "$gst/gst-launch-1.0" -q pipewiresrc path="$node" do-timestamp=true keepalive-time=1000 \
    ! videorate drop-only=true max-rate=2 ! videoconvert ! jpegenc quality=93 ! fdsink fd=1 sync=false > "$tmp/frames" 2> "$tmp/errors" & capture=$!
sleep 4
# No session manager runs here, so join the two ends by hand.
pw-link "$(pw-link -o | grep shot)" "$(pw-link -i | grep gst)" || true
wait $capture || true
n=$(LC_ALL=C grep -aoP '\xff\xd8\xff' "$tmp/frames" | wc -l) # each JPEG starts this way
echo "Frames read: $n"
[ "$n" -ge 3 ] || { cat "$tmp/errors" "$tmp/log"; exit 1; }
