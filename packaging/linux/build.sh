#!/bin/sh
# Builds the Linux files into dist/. Needs: cargo install cargo-deb cargo-generate-rpm
set -eu
cd "$(dirname "$0")/../.."
arch=$(uname -m)
case "$arch" in x86_64) deb=amd64 ;; aarch64) deb=arm64 ;; *) echo "Unsupported: $arch" >&2; exit 1 ;; esac
cargo build --release --locked
rm -rf dist && mkdir -p dist/glyphlens
cp target/release/glyphlens packaging/linux/glyphlens.desktop packaging/glyphlens.svg LICENSE README.md dist/glyphlens/
cp -r licenses dist/glyphlens/
tar czf "dist/glyphlens-linux-$arch.tar.gz" -C dist glyphlens
rm -r dist/glyphlens
cargo deb --no-build --no-strip -o "dist/glyphlens-$deb.deb"
cargo generate-rpm -o "dist/glyphlens-$arch.rpm"
