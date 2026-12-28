#!/bin/sh
# Builds dist/glyphlens-ARCH.AppImage from target/release/glyphlens, with the GStreamer and
# PipeWire parts that read the screen inside, so it needs nothing installed.
# Needs, from Debian or Ubuntu: squashfs-tools gstreamer1.0-tools gstreamer1.0-plugins-base
# gstreamer1.0-plugins-good gstreamer1.0-pipewire
set -eu
cd "$(dirname "$0")/../.."
arch=$(uname -m)
case "$arch" in
    x86_64) sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64) sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
    *) echo "Unsupported: $arch" >&2; exit 1 ;;
esac
sys=/usr/lib/$arch-linux-gnu
app=target/appimage/AppDir
gst=$app/usr/lib/glyphlens/gst
rm -rf target/appimage
mkdir -p "$app/usr/bin" "$gst/bin" "$gst/lib" "$gst/plugins" "$gst/pipewire" "$gst/spa" "$gst/config" "$app/usr/share/doc/glyphlens/licenses" dist

cp target/release/glyphlens "$app/usr/bin/"
cp packaging/linux/glyphlens.desktop packaging/glyphlens.svg "$app/"
cp packaging/icon-128.png "$app/.DirIcon"
cp LICENSE licenses/* "$app/usr/share/doc/glyphlens/licenses/"
install -m755 packaging/linux/AppRun "$app/AppRun"

# Every file taken from the system, so their licences can be added too.
list=target/appimage/files
: > "$list"
take() { cp -L "$1" "$2"; echo "$1" >> "$list"; }

for t in gst-launch-1.0 gst-inspect-1.0; do
    take "/usr/bin/$t" "$gst/bin/"
    install -m755 packaging/linux/gst-wrapper "$gst/$t"
done
for e in pipewiresrc videorate videoconvert jpegenc fdsink; do
    f=$(gst-inspect-1.0 "$e" | sed -n 's/^ *Filename *//p')
    [ -n "$f" ] || { echo "GStreamer has no $e" >&2; exit 1; }
    [ -e "$gst/plugins/$(basename "$f")" ] || take "$f" "$gst/plugins/"
done
take /usr/share/pipewire/client.conf "$gst/config/"
for m in $(grep -v '^ *#' /usr/share/pipewire/client.conf | grep -o 'libpipewire-module-[a-z-]*' | sort -u); do
    [ ! -e "$sys/pipewire-0.3/$m.so" ] || take "$sys/pipewire-0.3/$m.so" "$gst/pipewire/"
done
mkdir "$gst/spa/support"
take "$sys/spa-0.2/support/libspa-support.so" "$gst/spa/support/"

# Libraries those files use, except glibc, which must match the running system.
for f in $(cat "$list"); do ldd "$f" 2>/dev/null | awk '$2 == "=>" && $3 ~ /^\// { print $3 }'; done | sort -u |
    grep -vE '/(libc|libm|libdl|librt|libpthread|libresolv|ld-linux[^/]*)\.so' > target/appimage/libs
while read -r l; do take "$l" "$gst/lib/"; done < target/appimage/libs

# Package files are listed under /usr/lib, or under /lib on some systems.
while read -r f; do
    p=$(dpkg -S "$(readlink -f "$f")" 2>/dev/null || dpkg -S "$f" 2>/dev/null || dpkg -S "$(readlink -f "$f" | sed 's|^/usr||')" 2>/dev/null || true)
    [ -n "$p" ] || { echo "No package owns $f" >&2; exit 1; }
    echo "$p" | head -1 | cut -d: -f1
done < "$list" > target/appimage/owners
sort -u target/appimage/owners > target/appimage/packages
while read -r p; do cp -L "/usr/share/doc/$p/copyright" "$app/usr/share/doc/glyphlens/licenses/$p.txt"; done < target/appimage/packages

runtime=target/appimage/runtime
curl -fsSL --retry 3 "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" -o "$runtime"
echo "$sum  $runtime" | sha256sum -c - >/dev/null
mksquashfs "$app" target/appimage/fs -root-owned -noappend -quiet -no-progress -comp zstd
cat "$runtime" target/appimage/fs > "dist/glyphlens-$arch.AppImage"
chmod +x "dist/glyphlens-$arch.AppImage"
