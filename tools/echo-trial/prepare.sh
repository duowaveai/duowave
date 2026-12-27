#!/bin/sh
# The trial's sound, 16 kHz mono, put into a folder outside git: prepare.sh <folder> <our phrases> <lab>
#   our phrases: a folder with *-ru.wav, synthesized speech
#   lab: voices/test/cv*.wav (Common Voice, CC0) and data/rir (OpenSLR 28, simulated rooms, Apache-2.0)
set -eu
out=$1; ours=$2; lab=$3
mkdir -p "$out/ours" "$out/people" "$out/rooms"
to16() { ffmpeg -v error -y -i "$1" -ar 16000 -ac 1 -c:a pcm_s16le "$2"; }
for file in "$ours"/*-ru.wav; do to16 "$file" "$out/ours/$(basename "$file")"; done
n=0
for file in $(ls "$lab"/voices/test/cv*.wav | awk 'NR % 4 == 1' | head -15); do
  n=$((n + 1)); to16 "$file" "$out/people/person-$(printf %02d $n).wav"
done
for size in smallroom mediumroom; do
  n=0
  for file in $(ls "$lab"/data/rir/${size}__* | awk 'NR % 151 == 7' | head -3); do
    n=$((n + 1)); to16 "$file" "$out/rooms/$size-$n.wav"
  done
done
ls "$out"/*
