#!/bin/sh
# Exercise the real room with a missing declaration and two successful atomic edits.
set -eu
cd "$(dirname "$0")/../.."
app="$PWD/out/Setup/Meshwright Walk.app"
codesign --verify --strict "$app"
testdir=$(mktemp -d "$PWD/target/live-test.XXXXXXXX")
trap 'if [ -n "${pid:-}" ]; then kill "$pid" 2>/dev/null || true; fi; rm -rf "$testdir"' EXIT
cp -R examples/LivingRoom.mesh examples/room-layout.mesh examples/setup examples/living examples/materials "$testdir/"
echo '    include "edit.mesh"' >> "$testdir/LivingRoom.mesh"
echo '# empty' > "$testdir/edit.mesh"
log="$testdir/test.log"
MW_WALK_SOURCE="$testdir/LivingRoom.mesh" "$app/Contents/MacOS/MeshwrightWalk" --probe "$testdir/shots" 1920 3 >"$log" 2>&1 &
pid=$!
wait_for() {
    until grep -q "^$1" "$log"; do
        kill -0 "$pid" 2>/dev/null || { cat "$log"; exit 1; }
        sleep 0.05
    done
}
edit() {
    echo "$1" > "$testdir/temp"
    mv "$testdir/temp" "$testdir/edit.mesh"
}
shot="$testdir/shots/Entrance.png"
wait_for "revision 1 "
cp "$shot" "$testdir/before.png"
edit 'bad = missing('
wait_for "error:"
cmp "$shot" "$testdir/before.png"
edit 'marker = box(220mm,520mm,230mm).offset(-.3,0,1.4).material(trim)'
wait_for "revision 2 "
if cmp -s "$shot" "$testdir/before.png"; then echo 'Missing prop'; exit 1; fi
cp "$shot" "$testdir/prop.png"
edit 'marker = box(220mm,520mm,230mm).offset(-.3,0,1.4).material(timber)'
wait_for "revision 3 "
wait "$pid"
pid=
cat "$log"
if cmp -s "$shot" "$testdir/prop.png"; then echo 'Missing material update'; exit 1; fi
