#!/usr/bin/env bash
# Puts Maestro, the robot finger, into a folder:   maestro.sh <folder>
set -euo pipefail
cd "$1"
curl -fsSLO https://github.com/mobile-dev-inc/Maestro/releases/download/cli-2.14.0/maestro.zip
echo "8ec4d45b57d8fe1cabac5063fba93fe8badd1b0768a01918be2c192b28b96500  maestro.zip" | shasum -a 256 -c
unzip -q maestro.zip
