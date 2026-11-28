#!/usr/bin/env bash
# Bumps version + hashes in packaging/nix/package.nix to a release.
#   ./scripts/update-nix.sh [version]   (defaults to the latest GitHub release)
set -euo pipefail
cd "$(dirname "$0")/.."

file=packaging/nix/package.nix
repo=Netflate/LumineCapture

cur=$(grep -oP '^\s*version = "\K[^"]+' "$file")
new=${1:-$(curl -fsSL ${GH_TOKEN:+-H "Authorization: Bearer $GH_TOKEN"} \
  "https://api.github.com/repos/$repo/releases/latest" | jq -r .tag_name)}
new=${new#v}

if [[ -z $new || $new == "null" ]]; then
  echo "couldn't work out the release version" >&2
  exit 1
fi
if [[ $new == "$cur" ]]; then
  echo "already at $cur"
  exit 0
fi

echo "$cur -> $new"

# Update version
sed -i "s|version = \"$cur\";|version = \"$new\";|" "$file"

# Update amd64 hash
old_amd64=$(grep -oP '^\s*amd64 = "\K[^"]+' "$file")
new_amd64=$(nix store prefetch-file --json \
  "https://github.com/$repo/releases/download/v$new/lumine-capture_$new-1_amd64.deb" | jq -r .hash)
sed -i "s|amd64 = \"$old_amd64\";|amd64 = \"$new_amd64\";|" "$file"

# Update arm64 hash
old_arm64=$(grep -oP '^\s*arm64 = "\K[^"]+' "$file")
new_arm64=$(nix store prefetch-file --json \
  "https://github.com/$repo/releases/download/v$new/lumine-capture_$new-1_arm64.deb" | jq -r .hash)
sed -i "s|arm64 = \"$old_arm64\";|arm64 = \"$new_arm64\";|" "$file"

echo "updated amd64: $old_amd64 -> $new_amd64"
echo "updated arm64: $old_arm64 -> $new_arm64"
