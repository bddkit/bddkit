#!/bin/sh
# interrupt.sh <feature> <marker>: runs one feature of this fixture, sends the
# run one SIGINT once selftest/out/interrupt.<marker> exists, and prints its
# exit code and the processes it left behind. Run from the repository root.
#
# The processes carry `selftest-<run id>` in their arguments, and bddkit prints
# that id, so no process of another run can match. Whatever the run left is
# killed on every way out of this script: it lives in a process group of its
# own, and nobody else knows it.
set -u
out=selftest/out
mkdir -p "$out"
rm -f "$out"/interrupt.*

"${BDDKIT_BIN:-target/debug/bddkit}" run --config selftest/fixtures/interrupt/bddkit.yaml \
  --events "$out/interrupt.ndjson" "selftest/fixtures/interrupt/features/$1.feature" \
  >"$out/interrupt.stdout" 2>"$out/interrupt.stderr" &
run=$!

left() {
  id=$(sed -n '/^run /{s///p;q;}' "$out/interrupt.stdout")
  [ -n "$id" ] && pgrep -f "selftest-$id"
}
cleanup() {
  [ -n "$run" ] && kill -KILL "$run" 2>/dev/null
  for pid in $(left); do kill -KILL "$pid"; done
}
trap cleanup EXIT
trap 'exit 1' INT TERM

tries=0
until [ -e "$out/interrupt.$2" ]; do
  tries=$((tries + 1))
  if [ "$tries" -gt 200 ] || ! kill -0 "$run" 2>/dev/null; then
    echo "no interrupt.$2 from the run"
    cat "$out/interrupt.stdout" "$out/interrupt.stderr"
    exit 1
  fi
  sleep 0.05
done

# The process is alive now, so a lookup that finds nothing is broken, and its
# "nothing left" below would mean nothing.
if [ -z "$(left)" ]; then
  echo "cannot find the process the run started"
  exit 1
fi

kill -INT "$run"
wait "$run"
code=$?
run=
echo "exit code: $code"
# A process killed a moment ago may still be listed.
tries=0
while [ -n "$(left)" ] && [ "$tries" -lt 20 ]; do
  tries=$((tries + 1))
  sleep 0.05
done
echo "left behind: $(left | wc -l | tr -d ' ')"
