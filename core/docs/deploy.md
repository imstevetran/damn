---
title: "Put a Damn site or service online"
description: "Deploy what you wrote in Damn: a web app on Cloudflare, GitHub Pages or Netlify, a server on Cloudflare Workers, on any host with Node or on your own Linux server, with HTTPS and your own domain. Every step, with the commands."
---

# Put it online

It works on your machine. Damn right it does. Here's how to give it an
address other people can open.

## Pick a row

| You made | Easiest place | What you upload |
| --- | --- | --- |
| A web app or a game for the browser (`damn new web`, `damn new game`) | [Cloudflare](#a-web-app-on-cloudflare), [GitHub Pages](#a-web-app-on-github-pages) or [Netlify](#a-web-app-anywhere-else) | A folder of files |
| An API or a server that keeps nothing in memory (`damn new server`) | [Cloudflare Workers](#a-server-on-cloudflare) | One JavaScript file |
| A server with a database, WebSockets or jobs on a schedule (`damn new server`, `damn new service`) | [A host that runs Node](#a-server-on-a-host-that-runs-node) or [your own server](#a-server-on-your-own-linux-machine) | One JavaScript file, or one native program |

Phone apps go to the app stores instead: [Make an app for iPhone and Android](make/mobile-app.html).

## A web app: build it first

```sh
damn new web my-site
cd my-site
damn build --target web --release src/app.dnx -o build/site
```

`build/site` is the whole site: `index.html`, `app.js` and your pictures.
There's nothing to run on the server, so any host that serves files can have
it. `--release` makes it small; leave it out and visitors download your
debugging tools.

### A web app on Cloudflare

```sh
npx wrangler login    # once: opens your browser to sign in
npx wrangler deploy --assets build/site --name my-site --compatibility-date 2025-09-01
```

It prints the address, `https://my-site.<your-name>.workers.dev`. Run the
second line again to publish a new version.

### A web app on GitHub Pages

This builds and publishes the site each time you push to `main`. In the
repository, choose Settings > Pages > Source: **GitHub Actions**, then add
`.github/workflows/pages.yml`:

{% raw %}
```yaml
name: Pages
on:
  push:
    branches: [main]
permissions:
  contents: read
  pages: write
  id-token: write
jobs:
  deploy:
    runs-on: ubuntu-latest
    environment:
      name: github-pages
      url: ${{ steps.pages.outputs.page_url }}
    steps:
      - uses: actions/checkout@v7
      - uses: actions/setup-node@v7
        with:
          node-version: 22
      - run: npm install -g damn-lang
      - run: damn build --target web --release src/app.dnx -o build/site
      - uses: actions/upload-pages-artifact@v5
        with:
          path: build/site
      - id: pages
        uses: actions/deploy-pages@v5
```
{% endraw %}

The site is at `https://<you>.github.io/<repository>/`.

### A web app anywhere else

- **Netlify:** `npx netlify deploy --prod --dir build/site`
- **Your own nginx or Apache, or an S3 bucket:** copy what's in `build/site` to the folder it serves.

### Real addresses, without the hash

A new app keeps the screen after a `#` (`example.com/#/house/3`). That works
on every host. For `example.com/house/3`, build with `--paths`, and the host
must give `index.html` for an address that has no file:

- **Netlify** and **GitHub Pages:** nothing to do. The build writes `_redirects` for the first and `404.html` for the second.
- **Cloudflare:** in damn.json, set `"ui": {"browser": {"host": "cloudflare"}}`, and deploy with a `wrangler.toml` that has `not_found_handling`:

```toml
name = "my-site"
compatibility_date = "2025-09-01"

[assets]
directory = "build/site"
not_found_handling = "single-page-application"
```

- **nginx:** `try_files $uri $uri/ /index.html;`
- **A site in a folder** (`<you>.github.io/my-site/`): say which, too: `--paths --base /my-site/`.

## A server on Cloudflare

Cloudflare runs your handler near whoever asks, and there's no machine to
look after. From a project made with `damn new server my-api`:

```sh
damn build --target worker src/main.dn -o build/worker
```

The build writes a `wrangler.toml` beside the Worker, which is enough for an
API. The starter also has a page in `public/`, and a Worker has no disk to
read it from. Add this to damn.json and build again, and Cloudflare serves
`public/` itself:

```json
"worker": { "assets": "public" }
```

Then, in `build/worker`:

```sh
npx wrangler dev                   # try it on this computer first
npx wrangler deploy                # put it online
npx wrangler secret put API_KEY    # a secret, which the code reads with env.get("API_KEY")
```

Know these before you choose it:

- **Variables don't last.** Cloudflare runs many copies and stops them when it likes. The starter's notes, kept in a `var`, will come and go.
- **No database connections.** `sql` can't open one from a Worker. Call a database that answers over HTTP, or pick a host below.
- **Schedules are cron triggers, in UTC.** `schedule "daily at 08:00" func report()` runs at 8:00 UTC, and the build writes the trigger in its `wrangler.toml`. Cloudflare's shortest is a minute, and an interval has to divide an hour or a day evenly; the build refuses the others. To run one while trying the Worker with `npx wrangler dev`: `curl "http://localhost:8787/cdn-cgi/handler/scheduled?cron=0+8+*+*+*"`.
- **The build keeps your changes to `wrangler.toml`**, except between `# damn:start` and `# damn:end`, which it writes again. If `build/` isn't in git, neither are they: set variables with `npx wrangler secret put` or in the dashboard.
- **Limit how often someone may ask** with `ratelimit.check("LOGIN", email)`, and `"worker": {"ratelimits": {"LOGIN": {"limit": 5, "period": 60}}}` in damn.json.
- **Work after the reply** has about 30 seconds. An async function called without `await` finishes in that time, and so does a `timer.after`.
- **WebSockets need a `durable class`**, which holds them (`durable.connect("Room", name, req)`); `server.listen`'s `live` doesn't run there.
- **Data and shared state** go in a `durable class` too: a Durable Object, with a SQLite database of its own. A Worker's variables can be gone at any time.
- **A handler that makes requests is an `async func`.** The build tells you if it isn't.

## A server on a host that runs Node

Render, Railway, Fly.io, Google Cloud Run and most others run a Node program
or a container. Build one JavaScript file; there are no packages to install
beside it:

```sh
damn build --target js --release src/main.dn -o build/server.js
HOST=0.0.0.0 PORT=8080 node build/server.js
```

Two variables matter:

- **`HOST=0.0.0.0`** lets other machines in. Without it a Damn server answers only its own computer, and the host will say your app never started. It's the first thing to check.
- **`PORT`** is the port to listen on. Most hosts set it, and the starters read it.

If the host asks for a start command, it's `node build/server.js`. Run it from
the project's folder, since `public/` is found from there. If it asks for a
container, this is the whole `Dockerfile`:

```dockerfile
FROM node:22-slim
WORKDIR /app
COPY build/server.js ./
COPY public ./public
ENV HOST=0.0.0.0 PORT=8080
EXPOSE 8080
USER node
CMD ["node", "server.js"]
```

A service with jobs on a schedule has to stay running: turn off the setting
that puts an idle app to sleep. Its `/health` page is what to give the host as
the health check.

## A server on your own Linux machine

Build one native program. It needs nothing installed to run, and is made on
Linux for Linux (`damn build` there needs [Rust](https://rustup.rs)):

```sh
damn build --release src/main.dn -o my-api
```

Put `my-api` and `public/` in `/opt/my-api` on the server, and let systemd
start it, and start it again if it stops. In
`/etc/systemd/system/my-api.service`:

```ini
[Unit]
Description=my-api
After=network.target

[Service]
WorkingDirectory=/opt/my-api
ExecStart=/opt/my-api/my-api
Environment=PORT=8080
DynamicUser=yes
StateDirectory=my-api
Restart=always

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl enable --now my-api
journalctl -u my-api -f    # what it prints
```

The program may write only in `/var/lib/my-api`, so that's where a SQLite
file goes: `sql.open("/var/lib/my-api/app.db")`.

No Rust on the server? Copy `build/server.js` from the section above instead
and make it `ExecStart=/usr/bin/node /opt/my-api/server.js`.

### HTTPS

Leave `HOST` alone, so only this machine reaches the program, and put
[Caddy](https://caddyserver.com) in front. It gets the certificate and renews
it. The whole `/etc/caddy/Caddyfile`:

```text
api.example.com {
    reverse_proxy 127.0.0.1:8080
}
```

A Damn server can also [serve HTTPS itself](make/web-service.html#https), if
you already have a certificate.

## Your own domain

1. Tell the host the name: Cloudflare under the Worker's Settings > Domains & Routes, GitHub under Settings > Pages > Custom domain, Netlify under Domain management.
2. Add the DNS record it shows you, where you bought the domain. For your own server, that's an `A` record with the server's address.
3. Wait. It usually takes minutes, sometimes a few hours.

## Before you tell anyone

- Open it on a phone, off your Wi-Fi.
- Open an inner screen's address in a new tab, and reload it.
- `curl -i https://your-address/nope`: a server should say `404`, not `200`.
- No password or key is in the code or in a web page. They go in the host's secrets, read with `env.get`.
- If it keeps data, know where the backup is.

## When it doesn't work

| What you see | Why | Fix |
| --- | --- | --- |
| The host says the app didn't start, or a 502 | It's listening only to its own machine | `HOST=0.0.0.0` |
| A 404 when reloading an inner screen | Real paths, and a host that doesn't know them | [Real addresses](#real-addresses-without-the-hash) |
| A blank page in a folder like `/my-site/` | Built with `--paths` for the top of a domain | Add `--base /my-site/` |
| `/` is a 404 but the API works | `public/` isn't in the folder the program started in | Copy it beside the program |
| Data disappears | It's in a `var`, and the program restarted | Keep it in a database (`damn guide sql`) |

Something here wrong or missing? [Open an issue](https://github.com/imstevetran/damn/issues).
