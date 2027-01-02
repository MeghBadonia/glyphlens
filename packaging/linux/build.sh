#!/bin/sh
# Builds dist/glyphlens-linux-ARCH.tar.gz, the file that install.sh downloads, and the Fedora .rpm.
# Needs: cargo install cargo-generate-rpm
set -eu
cd "$(dirname "$0")/../.."
arch=$(uname -m)
cargo build --release --locked
rm -rf dist && mkdir -p dist/glyphlens
cp target/release/glyphlens packaging/linux/glyphlens.desktop packaging/glyphlens.svg LICENSE dist/glyphlens/
cp -r licenses dist/glyphlens/
tar czf "dist/glyphlens-linux-$arch.tar.gz" -C dist glyphlens
rm -r dist/glyphlens
cargo generate-rpm -o "dist/glyphlens-$arch.rpm"
