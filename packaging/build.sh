#!/bin/sh
# Builds the release files into dist/. Needs: cargo install cargo-generate-rpm
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked
rm -rf dist && mkdir -p dist/glyphlens
cp target/release/glyphlens packaging/glyphlens.desktop packaging/glyphlens.svg LICENSE README.md dist/glyphlens/
cp -r licenses dist/glyphlens/
tar czf dist/glyphlens-linux-x86_64.tar.gz -C dist glyphlens
cargo generate-rpm -o dist/glyphlens-x86_64.rpm
rm -r dist/glyphlens
cd dist
for f in *; do sha256sum "$f" > "$f.sha256"; done
