#!/usr/bin/env bash
# Builds the playable examples on the site (core/docs/play/): each example
# compiled for the web into play/<name>/app/, with its source as highlighted
# HTML in play/<name>/source.html. The docs mirror publishes core/docs, so
# run this after changing an example or the compiler, and commit the result.
#
#   scripts/build-play.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
core="$root/core"
play="$core/docs/play"

cargo build -q -p elysium --manifest-path "$root/Cargo.toml"
elysium="$root/target/debug/elysium"

# name|source (from core/examples)|title
examples=(
  "paddle|game/paddle.dn|Paddle"
  "rocket|game/rocket.dn|Rocket"
  "sprites|sprites/sprites.dn|Sprites"
  "starminer|starminer/starminer.dn|Star Miner"
  "fingers|game/fingers.dn|Fingers"
  "puppy|puppy/puppy.dn|Puppy cursor"
  "counter|counter.dnx|Counter"
  "todos|todo_app.dnx|Todos"
  "gallery|gallery/gallery.dnx|Gallery"
)

for entry in "${examples[@]}"; do
  name="${entry%%|*}"
  rest="${entry#*|}"
  source="$core/examples/${rest%%|*}"
  title="${rest#*|}"
  out="$play/$name"
  rm -rf "${out:?}"
  mkdir -p "$out"
  "$elysium" build --target web --source-maps "$source" -o "$out/app" > /dev/null
  "$elysium" highlight "$source" --format html --output "$out/source.html"
  # The page's own title and description, for search results and links.
  TITLE="$title" perl -0pi -e 's{<title>[^<]*</title>}{"<title>$ENV{TITLE} — an Elysium example</title>\n<meta name=\"description\" content=\"$ENV{TITLE}, written in Elysium and compiled for the web. The same source runs natively, on phones and in the browser.\">"}e' "$out/app/index.html"
  echo "built $name"
done

"$elysium" highlight-css > "$play/highlight.css"
