#!/usr/bin/env bash
# Downloads the recording the tests play into recordings/, and checks it against the release's
# checksums. Does nothing if it's already there and intact.
set -euo pipefail

release=https://github.com/benhigham/ace-dualsense-feedback/releases/download/recordings-ace-0.10.1
recording=amg-collision-light-20261214-183145.acetrec

mkdir -p "$(dirname "$0")/../recordings"
cd "$(dirname "$0")/../recordings"

download() {
  curl --fail --location --no-progress-meter --retry 3 --output "$1" "$release/$1"
}

check() {
  grep --fixed-strings "  $recording" SHA256SUMS | sha256sum --check "$@"
}

if ! check --status 2> /dev/null; then
  download SHA256SUMS
  download "$recording"
  check
fi
