#!/usr/bin/env bash
# Files search engines and AI assistants read, made from the site as it is:
#   sitemap.xml   every page (and the Markdown sources)
#   llms-full.txt the guides for AI assistants in one file (llmstxt.org)
# Usage: scripts/site-extras.sh <site folder>   (the copy that gets published)
set -euo pipefail
SITE="${1:?the site folder}"
BASE="https://damnlang.org"
TODAY="$(date -u +%Y-%m-%d)"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

# The changelog as a page of the site (changelog.html), from CHANGELOG.md.
if [[ -f "$ROOT/CHANGELOG.md" ]]; then
  {
    echo '---'
    echo 'title: "Damn: what changed"'
    echo 'description: "Every release of Damn, newest first: what it added, what it fixed, and how to upgrade."'
    echo '---'
    echo
    cat "$ROOT/CHANGELOG.md"
  } > "$SITE/changelog.md"
fi

{
  echo '<?xml version="1.0" encoding="UTF-8"?>'
  echo '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">'
  (cd "$SITE" && find . \( -name '*.html' -o -name '*.md' -o -name 'llms*.txt' \) -not -name '404.html' -not -name 'questions.html' -not -path './play/*/*/*' -not -path './play/*/source.html' -not -path './templates/demo/*' -not -path './_layouts/*' | sort) |
    while read -r f; do
      f="${f#./}"
      case "$f" in
        index.html) url="$BASE/" ;;
        */index.html) url="$BASE/${f%index.html}" ;;
        *) url="$BASE/$f" ;;
      esac
      # GitHub Pages shows each Markdown file as a page; one with front
      # matter only as that page, not as the file itself.
      if [[ "$f" == *.md ]] && head -1 "$SITE/$f" | grep -q '^---$'; then
        if [[ "$f" == index.md || "$f" == */index.md ]]; then
          echo "  <url><loc>$BASE/${f%index.md}</loc><lastmod>$TODAY</lastmod></url>"
          continue
        fi
        echo "  <url><loc>$BASE/${f%.md}.html</loc><lastmod>$TODAY</lastmod></url>"
        continue
      fi
      echo "  <url><loc>$url</loc><lastmod>$TODAY</lastmod></url>"
      if [[ "$f" == *.md ]]; then echo "  <url><loc>$BASE/${f%.md}.html</loc><lastmod>$TODAY</lastmod></url>"; fi
    done
  echo '</urlset>'
} > "$SITE/sitemap.xml"

{
  echo "# Damn: the full guide for AI assistants"
  echo
  echo "Made from $BASE on $TODAY. Start with the first part; the language reference and the UI guide follow."
  for doc in ai.md build.md faq.md make/game.md make/mobile-app.md make/web-app.md make/desktop-and-cli.md make/web-service.md make/boards.md make/devices.md deploy.md SYNTAX.md UI.md PORT.md; do
    if [[ -f "$SITE/$doc" ]]; then
      printf '\n\n---\n\n<!-- %s/%s -->\n\n' "$BASE" "$doc"
      # Without the front matter (the page's title and description for the site).
      awk 'NR == 1 && /^---$/ { fm = 1; next } fm && /^---$/ { fm = 0; next } !fm && !/^\{% (end)?raw %\}$/' "$SITE/$doc"
    fi
  done
} > "$SITE/llms-full.txt"

echo "Wrote $SITE/sitemap.xml ($(grep -c '<url>' "$SITE/sitemap.xml") pages) and $SITE/llms-full.txt ($(wc -c < "$SITE/llms-full.txt" | tr -d ' ') bytes)"
