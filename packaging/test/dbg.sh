export XDG_RUNTIME_DIR=$(mktemp -d); export XDG_CONFIG_HOME=$XDG_RUNTIME_DIR XDG_CACHE_HOME=$XDG_RUNTIME_DIR; T=$XDG_RUNTIME_DIR
mkdir -p $T/pipewire/pipewire.conf.d
own=$PWD/target/appimage/AppDir/usr/lib/glyphlens/gst/gst-launch-1.0
run() { # name gst source-args
  local g=$2; shift 2
  GST_DEBUG=pipewiresrc:4 timeout 8 $g pipewiresrc "$@" ! videorate drop-only=true max-rate=2 ! videoconvert ! jpegenc ! fdsink fd=1 sync=false >$T/f 2>$T/e & 
  sleep 3; pw-link "$(pw-link -o | grep shot)" "$(pw-link -i | grep gst)"; sleep 1; pw-link -l; pw-cli ls Node | grep node.name; wait $!
  echo "RESULT $g $*: $(LC_ALL=C grep -aoP '\xff\xd8\xff' $T/f | wc -l) frames"; grep -av "^$" $T/e | tail -12 | cut -c1-200; }
echo "=== spa source"
cat > $T/pipewire/pipewire.conf.d/t.conf <<'C'
context.spa-libs = { videotestsrc = videotestsrc/libspa-videotestsrc }
context.objects = [ { factory = spa-node-factory args = { factory.name = videotestsrc node.name = shot media.class = Video/Source node.driver = true priority.driver = 2000 } } ]
C
pipewire >$T/log 2>&1 & P=$!; sleep 2
id=$(pw-cli ls Node | awk '$1 == "id" { id = $2 + 0 } /node.name = "shot"/ { print id }'); echo id $id
for g in /usr/bin/gst-launch-1.0 $own; do run x $g path=$id do-timestamp=true keepalive-time=1000; done
kill $P; sleep 1; cat $T/log | tail
echo "=== gst source"; rm $T/pipewire/pipewire.conf.d/t.conf
pipewire >$T/log 2>&1 & P=$!; sleep 2
gst-launch-1.0 -q videotestsrc is-live=true ! video/x-raw,format=BGRx,width=1280,height=720,framerate=30/1 ! pipewiresink mode=provide stream-properties="p,media.class=Video/Source,node.name=shot" & S=$!; sleep 2
id=$(pw-cli ls Node | awk '$1 == "id" { id = $2 + 0 } /node.name = "shot"/ { print id }'); echo id $id
for g in /usr/bin/gst-launch-1.0 $own; do run x $g path=$id do-timestamp=true keepalive-time=1000; done
kill $S $P; tail $T/log
