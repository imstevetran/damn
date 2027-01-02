#!/bin/sh
# Installs Damn (https://damnlang.org) on macOS or Linux:
#
#   curl -fsSL https://damnlang.org/install.sh | sh
#
# It downloads the latest release's binaries from GitHub, checks them
# against the release's own sha256 digests, and puts `damn` and the package
# manager `dpm` (with their old names, `elysium` and `epm`) in
# ~/.damn/bin, or in $DAMN_INSTALL/bin. DAMN_VERSION=0.8.0 picks a release.
set -eu

repo="imstevetran/damn"
dir="${DAMN_INSTALL:-$HOME/.damn}/bin"

say() { printf '%s\n' "$*"; }
fail() { say "damn: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "this needs \`$1\`, which isn't installed"; }

need curl
need gunzip

os="$(uname -s)"
arch="$(uname -m)"
case "$os/$arch" in
  Darwin/arm64) target="aarch64-apple-darwin" ;;
  Darwin/x86_64)
    # A shell under Rosetta on an Apple-silicon Mac still gets the right one.
    if [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
      target="aarch64-apple-darwin"
    else
      fail "there's no build for Intel Macs, only for Macs with Apple silicon. Damn, right? Build it from source instead: https://github.com/$repo"
    fi ;;
  Linux/x86_64 | Linux/amd64) target="x86_64-unknown-linux-gnu" ;;
  Linux/aarch64 | Linux/arm64) target="aarch64-unknown-linux-gnu" ;;
  *) fail "there's no build for $os on $arch yet. Build it from source: https://github.com/$repo" ;;
esac

# The release: the one asked for, or the latest (github.com's redirect to
# it, which has no hourly limit, unlike GitHub's API).
if [ -n "${DAMN_VERSION:-}" ]; then
  version="${DAMN_VERSION#v}"
else
  latest="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")" || fail "couldn't reach GitHub to find the latest release"
  version="${latest##*/v}"
fi
case "$version" in
  [0-9]*) ;;
  *) fail "couldn't work out the release's version" ;;
esac
base="https://github.com/$repo/releases/download/v$version"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# The checksums: the release's checksums.txt, or (for a release before it
# had one) the sha256 digests GitHub's API keeps for its files.
if curl -fsSL "$base/checksums.txt" -o "$tmp/checksums.txt" 2>/dev/null; then
  digest() { awk -v f="$1" '$2 == f { print $1; exit }' "$tmp/checksums.txt"; }
else
  auth=""
  [ -n "${GITHUB_TOKEN:-}" ] && auth="Authorization: Bearer $GITHUB_TOKEN"
  release="$(curl -fsSL ${auth:+-H "$auth"} "https://api.github.com/repos/$repo/releases/tags/v$version")" ||
    fail "couldn't get release v$version's checksums from GitHub (its API may be busy: wait a bit, or set GITHUB_TOKEN)"
  # One field to a line; an asset's "name" comes before its "digest".
  printf '%s' "$release" | tr ',' '\n' > "$tmp/release.txt"
  digest() {
    awk -v want="\"$1\"" '
      /"name":/ { mine = index($0, want) > 0 }
      mine && /"digest":/ { sub(/.*"sha256:/, ""); sub(/".*/, ""); print; exit }' "$tmp/release.txt"
  }
fi

sha() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# Downloads one tool (its new name first, then its old one) as $tmp/$3.
fetch() {
  for tool in "$1" "$2"; do
    name="$tool-$version-$target.gz"
    want="$(digest "$name")"
    [ -n "$want" ] || continue
    curl -fsSL "$base/$name" -o "$tmp/$name" || fail "couldn't download $name"
    [ "$(sha "$tmp/$name")" = "$want" ] || fail "$name doesn't match the release's checksum, so it wasn't installed"
    gunzip -c "$tmp/$name" > "$tmp/$3"
    chmod +x "$tmp/$3"
    return 0
  done
  fail "release v$version has no $1 binary for $target"
}

say "Installing Damn $version for $target..."
fetch damn elysium damn
fetch dpm epm dpm

mkdir -p "$dir"
mv "$tmp/damn" "$dir/damn"
mv "$tmp/dpm" "$dir/dpm"
ln -sf damn "$dir/elysium"
ln -sf damn "$dir/ely"
ln -sf dpm "$dir/epm"
say "Installed $("$dir/damn" --version) in $dir"

case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    line="export PATH=\"$dir:\$PATH\""
    case "${SHELL:-}" in
      */zsh) rc="$HOME/.zshrc" ;;
      */bash) if [ "$os" = "Darwin" ]; then rc="$HOME/.bash_profile"; else rc="$HOME/.bashrc"; fi ;;
      */fish) rc=""; say "Add it to your PATH: fish_add_path $dir" ;;
      *) rc="$HOME/.profile" ;;
    esac
    if [ -n "$rc" ]; then
      if ! grep -qsF "$dir" "$rc"; then
        printf '\n# Damn\n%s\n' "$line" >> "$rc"
        say "Added $dir to your PATH in $rc."
      fi
      say "Open a new terminal, or run: $line"
    fi ;;
esac

if [ "$os" = "Linux" ] && ! ldconfig -p 2>/dev/null | grep -q libasound.so.2; then
  say "Games need ALSA for sound: sudo apt install libasound2 (or your system's package)."
fi
say ""
say "Start a project: damn new app my-app"
say "Let the AI agents on this computer know the language: damn agents --everywhere"
