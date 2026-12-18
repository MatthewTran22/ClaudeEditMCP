#!/bin/sh
# The whole memory scenario against the page: fresh load, scroll at three zooms, play 2.5 minutes in
# several places, 50 edits, 50 undos, 10 minutes idle. TAG names the run. Needs the engine and Edge running
# (see company/MEMORY.md, "How to measure"). Writes $MEMTEST_DIR/results/<TAG>-*.json.
cd "$(dirname "$0")"
T=${1:-run}
./fresh.sh >/dev/null
node snap.js $T-0-loaded --heap
node act.js scroll
node snap.js $T-1-scrolled
node act.js play
node snap.js $T-2-played --heap
node act.js edits 50
node snap.js $T-3-50edits
node act.js undo 50
node snap.js $T-4-50undos --heap
node listeners.js | tee ${MEMTEST_DIR:-memtest-out}/$T-listeners.txt
sleep 300
node snap.js $T-5-idle5min
sleep 300
node snap.js $T-6-idle10min --heap
