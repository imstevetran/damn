---
title: Putting it online
description: hosting a web app or a server on Cloudflare, GitHub Pages, Netlify, a Node host, in a container or on your own Linux machine
---
# Putting it online

- **A web app** is a folder of files: `damn build --target web --release src/app.dnx -o build/site`, then upload `build/site` to any static host.
  - Cloudflare: `npx wrangler deploy --assets build/site --name my-site --compatibility-date 2025-09-01`.
  - Netlify: `npx netlify deploy --prod --dir build/site`.
  - GitHub Pages: build in a workflow, and publish with `actions/upload-pages-artifact` and `actions/deploy-pages`.
  - Screens are after a `#` unless built with `--paths`; a site in a folder also takes `--base /folder/`.
  - `"ui": {"browser": {"offline": true}}` in damn.json makes it open with no network after the first visit.
- **A server on Cloudflare**: `damn build --target worker src/main.dn -o build/worker`, then `npx wrangler deploy` there.
  - It has no disk, no `sql.open` and no `live` WebSockets, and a `var` doesn't last between requests: keep data and sockets in a `durable class` (`damn guide durable`).
  - A `schedule` is a cron trigger, in UTC, at most once a minute.
  - Files in `public/` are served with `"worker": {"assets": "public"}` in damn.json. The build writes it in `wrangler.toml`.
- **A server on a Node host or in a container**: `damn build --target js --release src/main.dn -o build/server.js`, then `HOST=0.0.0.0 node build/server.js`.
  - Without `HOST=0.0.0.0` it answers only its own computer. The starters read `PORT`.
  - `public/` is found from the folder the program is started in.
- **Your own Linux server**: `damn build --release src/main.dn -o my-api`, made on Linux, is one program with nothing to install beside it. Put Caddy or nginx in front for HTTPS.
- Secrets go in the host's settings and are read with `env.get("NAME")`, never in the code. A web page's code is public.

Every step, with the files to copy: https://damnlang.org/deploy.html
