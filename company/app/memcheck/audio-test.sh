#!/bin/sh
# Plays the reel from its start for 4 minutes and measures the page every minute: does the memory of the
# played sound come back? Needs Edge started with --autoplay-policy=no-user-gesture-required (headless and
# muted), or the page never starts its audio. TAG names the run.
cd "$(dirname "$0")"
T=${1:-audio}
./fresh.sh >/dev/null
node act.js click 100 546; sleep 1
node snap.js $T-audio-0-before-play
node act.js key ' '
for i in 1 2 3 4; do
  sleep 60
  node snap.js $T-audio-$i-playing-${i}min
done
node act.js key ' '
sleep 5
node snap.js $T-audio-5-stopped
