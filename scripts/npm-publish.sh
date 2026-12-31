#!/usr/bin/env bash
# Publish the package in this folder to npm, unless this version is already
# there: a release that stopped halfway can be run again.
set -euo pipefail
name=$(node -p "require('./package.json').name")
version=$(node -p "require('./package.json').version")
if [ "$(npm view "$name@$version" version 2>/dev/null || true)" = "$version" ]; then
  echo "$name $version is already on npm"
  exit 0
fi
npm publish --provenance
