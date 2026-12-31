---
title: Background jobs
description: schedule blocks, cron, a health page, spawn for busy work
modules: datetime.nextRun
---

# Background jobs

A `schedule` runs a function on a timetable while the program waits. Jobs run
on the program's own thread, between requests, so they share its variables
with no locks.

- A schedule is written as:
  - `"every 10 seconds"`, `"every 5 minutes"`, `"hourly"` or `"daily"`;
  - a clock time: `"daily at 08:00"` or `"every monday at 9:00"`;
  - a cron line: `"*/5 * * * *"`.

```elysium
var runs = 0

schedule "every 10 seconds" func job() {
    runs = runs + 1
}

/// Summary: The service's health, for the host to check.
func handle(req: Any) -> Any {
    let path: String = req.path
    if path == "/health" {
        return {"ok": true, "runs": runs}
    }
    nil
}

func main() {
    server.listen(8080, handle)
}
```

- On Cloudflare (`--target worker`) each schedule is a cron trigger the build writes in `wrangler.toml`. Its times are UTC, a minute is the shortest, and an interval has to divide an hour or a day evenly.
- Work that keeps the processor busy goes in the background with `spawn work(a, b)`. It gives a `Task`: `task.done()` says whether it has finished, and `task.result()` gives what it returned.
- `damn new service my-job` starts a project.
