#!/usr/bin/env bash
# Downloads the 24 recordings the tests play into recordings/ (about 960 MB), and checks them
# against the release's checksums. Only downloads the ones that are missing or damaged.
set -euo pipefail

release=https://github.com/benhigham/ace-dualsense-feedback/releases/download/recordings-ace-0.10.1

mkdir -p "$(dirname "$0")/../recordings"
cd "$(dirname "$0")/../recordings"

if [[ ! -s SHA256SUMS ]]; then
  # Moved into place once complete, so an interrupted download can't leave a shorter list behind.
  curl --fail --location --no-progress-meter --retry 3 --output SHA256SUMS.part "$release/SHA256SUMS"
  mv SHA256SUMS.part SHA256SUMS
fi

urls=()
while read -r sum name; do
  if ! sha256sum --check --status <<< "$sum  $name" 2> /dev/null; then
    urls+=("$release/$name")
  fi
done < SHA256SUMS

if ((${#urls[@]})); then
  echo "Downloading ${#urls[@]} recordings..."
  curl --fail --location --no-progress-meter --retry 3 --parallel --parallel-max 6 \
    --remote-name-all "${urls[@]}"
fi
sha256sum --check --strict --quiet SHA256SUMS
echo "All recordings are in place."
