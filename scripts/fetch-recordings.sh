#!/usr/bin/env bash
# Downloads the 24 recordings the tests play into recordings/ (about 960 MB), and checks them
# against the release's checksums. Only downloads the ones that are missing or damaged.
set -euo pipefail

release=https://github.com/benhigham/ace-dualsense-feedback/releases/download/recordings-ace-0.10.1

mkdir -p "$(dirname "$0")/../recordings"
cd "$(dirname "$0")/../recordings"

download() {
  curl --fail --location --no-progress-meter --retry 3 --remote-name-all "$@"
}

download "$release/SHA256SUMS"

urls=()
while read -r sum name; do
  if ! sha256sum --check --status <<< "$sum  $name" 2> /dev/null; then
    urls+=("$release/$name")
  fi
done < SHA256SUMS

if ((${#urls[@]})); then
  echo "Downloading ${#urls[@]} recordings..."
  download --parallel --parallel-max 6 "${urls[@]}"
fi
sha256sum --check --strict --quiet SHA256SUMS
echo "All recordings are in place."
