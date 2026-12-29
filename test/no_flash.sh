#!/usr/bin/env bash
# No white frame while the app starts:   no_flash.sh <start.mp4> ...
# Measures how bright each frame of the video is, from 16 (black) to 235 (white).
set -euo pipefail
for film in "$@"; do
  ffmpeg -v error -i "$film" -vf "signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-" -f null - |
    awk -F= -v film="$film" '/YAVG/ { n++; if ($2 > most) most = $2 }
      END { bad = !n || most > 190; print bad ? "BAD" : "ok ", film ": " n + 0 " frames, the brightest " most; exit bad }'
done
