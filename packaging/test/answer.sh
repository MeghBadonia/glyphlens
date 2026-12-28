#!/bin/sh
# Opens Glyphlens on a picture, with a stand-in for Ollama, and checks that it asks properly.
#   packaging/test/answer.sh ./glyphlens
# Needs: node, xvfb, and Mesa
set -eu
here=$(dirname "$(readlink -f "$0")")
export GLYPHLENS_TEST_LOG="$(mktemp)"
node "$here/ollama.js" & server=$!
trap 'kill $server' EXIT
sleep 2
code=0
LIBGL_ALWAYS_SOFTWARE=1 timeout 20 xvfb-run -a -s "-screen 0 1280x800x24" "$@" --image "$here/../../docs/assets/choice.png" || code=$?
[ "$code" = 124 ] || { echo "Glyphlens closed by itself: $code" >&2; exit 1; }
cat "$GLYPHLENS_TEST_LOG"; echo
[ "$(cat "$GLYPHLENS_TEST_LOG")" = ok ]
