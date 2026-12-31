---
title: Web services
description: server.listen, a handler or a route table, JSON, pages, files, streams of events and hosting
modules: server, ratelimit.check
---

# Web services

`server.listen(port, handle)` calls `handle(req)` for each request.
- What `handle` returns is the reply:
  - text;
  - a record, sent as JSON;
  - `server.html(...)`, `server.file(path)` or `server.response(status, body, headers)`;
  - `nil`, which sends a 404.
- `req` has `method`, `path`, `query`, `headers`, `body` and `bytes`.

```elysium
/// Summary: The reply to one request.
func handle(req: Any) -> Any {
    let path: String = req.path
    let user = server.route("/users/:id", path)
    if user != nil {
        return {"id": user.id, "method": req.method}
    }
    if path == "/" {
        return server.html("<h1>Hello</h1>")
    }
    if path == "/missing" {
        return server.json({"error": "gone"}, 410)
    }
    nil
}

func main() {
    server.listen(8080, handle)
}
```

- Instead of a handler, give a route table: `server.listen(8080, {"GET /users/:id": showUser, "POST /users": addUser})`.
  - Each function gets the path's parts as `req.params`.
  - A path that only other methods take gets a 405.
- `server.page("app.dnx", req)` serves a page built into the server, so one program carries its page and its API.
- `damn build --target worker server.dn` makes it a Cloudflare Worker: `worker.js` (`export default { fetch }`) and a `wrangler.toml`; `npx wrangler deploy` there deploys it.
  - The handler answers each request as before, and `server.page` serves the page from the same Worker.
  - `env.get` reads the Worker's variables and secrets.
  - A handler that makes requests is an `async func`, so `http` goes through fetch; the build refuses one that would wait.
  - An async function called without `await` finishes after the reply is sent (Cloudflare allows about 30 seconds), and so does a `timer.after`.
  - A `schedule` is a cron trigger, in UTC.
  - damn.json's `"worker": {"assets": "public"}` has Cloudflare serve the files in `public/`; `http.fetch("GET", "assets:/about.html", nil, nil)` reads one.
- `ratelimit.check("LOGIN", email)` is false once a key is past its limit: `"worker": {"ratelimits": {"LOGIN": {"limit": 5, "period": 60}}}` in damn.json (the period is 10 or 60 seconds). On Cloudflare it's Cloudflare's rate limiter, on every other target the program counts.
  - `server.pass(headers)` lets the site behind the Worker answer (the server its route is in front of, or the files deployed with it). The package `@damn/agent-pages` uses it to give AI agents any site's pages as Markdown.
  - `damn run --target worker server.dn` runs it on this computer.
- A server listens only on this computer. To serve other machines, use `server.listen({"port": 8080, "host": "0.0.0.0"}, handle)`, or set `HOST=0.0.0.0`.
- `damn new server my-api` starts a project. For jobs on a schedule, see `damn guide service`.
