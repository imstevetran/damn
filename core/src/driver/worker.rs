//! What a Cloudflare Worker (`--target worker`) needs beside its code: the
//! part of wrangler.toml that comes from the program and from damn.json's
//! "worker" (cron triggers, files), and the module's exports.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ast::{self, Item};
use crate::epm::manifest;
use crate::error::{CompileError, Result};

/// The build's part of wrangler.toml is between these lines, written again
/// each time; the rest of the file is the user's.
const START: &str = "# damn:start (written by `damn build`; it replaces this part)";
const END: &str = "# damn:end";

/// The settings damn.json's "worker" takes.
const SETTINGS: &[&str] = &[];

pub struct Config {
    /// Each cron line with the schedules it stands for, in the program's order.
    crons: Vec<(String, Vec<String>)>,
}

impl Config {
    pub fn of(file: &Path, program: &ast::Program) -> Result<Config> {
        let (_root, settings) = settings(file)?;
        if let Some(k) = settings.keys().find(|k| !SETTINGS.contains(&k.as_str())) {
            return Err(CompileError::new(format!("damn.json's \"worker\" has no setting {:?}. It takes: {}", k, SETTINGS.join(", "))));
        }
        let mut crons: Vec<(String, Vec<String>)> = Vec::new();
        for item in &program.items {
            let Item::Function(f) = &item.value else { continue };
            let Some(spec) = &f.schedule_expr else { continue };
            let line = cron(spec).map_err(|why| CompileError::new(format!("in a Worker, `schedule \"{}\" func {}` can't run: {}", spec, f.name, why)))?;
            match crons.iter_mut().find(|(c, _)| *c == line) {
                Some((_, specs)) if specs.contains(spec) => {}
                Some((_, specs)) => specs.push(spec.clone()),
                None => crons.push((line, vec![spec.clone()])),
            }
        }
        Ok(Config { crons })
    }

    /// The end of worker.js: what Cloudflare calls.
    pub fn exports(&self) -> String {
        let mut handlers = String::from("fetch: (request, env, ctx) => __ely.workerFetch(request, env, ctx)");
        if !self.crons.is_empty() {
            let table: serde_json::Map<String, Value> = self.crons.iter().map(|(c, specs)| (c.clone(), specs.clone().into())).collect();
            handlers.push_str(&format!(", scheduled: (event, env, ctx) => __ely.workerScheduled(event, env, ctx, {})", Value::Object(table)));
        }
        format!("\nexport default {{ {} }};\n", handlers)
    }

    /// The script that serves the Worker on this computer, with its triggers.
    pub fn here(&self, script: &str) -> String {
        let crons: Vec<&String> = self.crons.iter().map(|(c, _)| c).collect();
        script.replace("CRONS", &serde_json::to_string(&crons).unwrap_or_default())
    }

    /// The tables of wrangler.toml the program and damn.json ask for: each
    /// table's name, and its text.
    fn tables(&self) -> Vec<(&'static str, String)> {
        let mut tables = Vec::new();
        if !self.crons.is_empty() {
            let list: Vec<String> = self.crons.iter().map(|(c, _)| toml_text(c)).collect();
            tables.push(("triggers", format!("# The program's schedules, in UTC.\n[triggers]\ncrons = [{}]\n", list.join(", "))));
        }
        tables
    }

    /// Put them in the wrangler.toml in `dir`, in the build's own part.
    pub fn write(&self, dir: &Path) -> Result<()> {
        let path = dir.join("wrangler.toml");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let (own, before) = split(&text);
        let mut tables = self.tables();
        // Cloudflare keeps the triggers it has when none are given: a program
        // that had schedules says it has none now.
        if self.crons.is_empty() && before.contains("[triggers]") {
            tables.push(("triggers", "[triggers]\ncrons = []\n".into()));
        }
        // A table the user wrote stays theirs (TOML takes each once).
        tables.retain(|(name, text)| {
            let theirs = own.lines().any(|l| table_name(l).is_some_and(|t| t == *name || t.starts_with(&format!("{}.", name))));
            if theirs {
                println!("wrangler.toml has its own [{}], left as it is. The program asks for:\n{}", name, text);
            }
            !theirs
        });
        for json in ["wrangler.json", "wrangler.jsonc"] {
            if !tables.is_empty() && dir.join(json).exists() {
                println!("{} is there too, and wrangler reads it before wrangler.toml: it needs what's in wrangler.toml", json);
            }
        }
        let mut out = own.trim_end().to_string();
        out.push('\n');
        if !tables.is_empty() {
            let parts: Vec<String> = tables.into_iter().map(|(_, t)| t).collect();
            out.push_str(&format!("\n{}\n{}{}\n", START, parts.join("\n"), END));
        }
        if out != text {
            std::fs::write(&path, out).map_err(|e| CompileError::new(format!("couldn't write {}: {}", path.display(), e)))?;
        }
        Ok(())
    }
}

/// wrangler.toml without the build's part, and that part.
fn split(text: &str) -> (String, String) {
    let Some(a) = text.find("# damn:start") else { return (text.to_string(), String::new()) };
    let b = text[a..].find(END).map(|i| a + i + END.len()).unwrap_or(text.len());
    (format!("{}\n\n{}", text[..a].trim_end(), text[b..].trim_start()), text[a..b].to_string())
}

/// `[a.b]` or `[[a.b]]`: the table a line starts.
fn table_name(line: &str) -> Option<&str> {
    let t = line.trim().strip_prefix('[')?.trim_start_matches('[');
    t.split(']').next().map(str::trim)
}

fn toml_text(s: &str) -> String {
    // (A JSON string is a TOML one.)
    Value::from(s).to_string()
}

/// The project's folder, and damn.json's "worker".
fn settings(file: &Path) -> Result<(PathBuf, serde_json::Map<String, Value>)> {
    let root = std::fs::canonicalize(file).ok().and_then(|f| f.parent().and_then(manifest::find_project_root));
    let Some(root) = root else { return Ok((PathBuf::new(), Default::default())) };
    let json: Value = std::fs::read_to_string(manifest::project_file(&root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    match json.get("worker") {
        None => Ok((root, Default::default())),
        Some(Value::Object(o)) => Ok((root, o.clone())),
        Some(_) => Err(CompileError::new("damn.json's \"worker\" is a record of settings: {\"worker\": {}}")),
    }
}

const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// A schedule as a cron trigger's line (UTC), or why it can't be one. The
/// schedules are the runtime's (`cronOf` and `intervalMs` in js_runtime.js);
/// one that starts over each hour or day has to fit in it evenly.
fn cron(spec: &str) -> std::result::Result<String, String> {
    let s = spec.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = s.split(' ').collect();
    // Cron already. (Cloudflare counts the week's days from 1, cron from 0: named, they're the same.)
    if words.len() == 5 && s.chars().all(|c| c.is_ascii_digit() || "*,/- ".contains(c)) {
        if words[2] != "*" && words[4] != "*" {
            return Err("it names days of the month and days of the week together. Write it as two schedules".into());
        }
        return Ok(format!("{} {} {} {} {}", words[0], words[1], words[2], words[3], days(words[4]).ok_or("its days of the week aren't 0 to 7")?));
    }
    match s.as_str() {
        "minutely" => return Ok("* * * * *".into()),
        "hourly" => return Ok("0 * * * *".into()),
        "daily" => return Ok("0 0 * * *".into()),
        "weekly" => return Ok("0 0 * * SUN".into()),
        "monthly" | "every month" => return Ok("0 0 1 * *".into()),
        _ => {}
    }
    if let ["every", rest @ ..] = words.as_slice() {
        let (n, unit) = match rest {
            [unit] => (Some(1), *unit),
            [n, unit] => (n.parse::<u64>().ok(), *unit),
            _ => (None, ""),
        };
        let seconds = match unit.trim_end_matches('s') {
            "second" => 1,
            "minute" => 60,
            "hour" => 3600,
            "day" => 86400,
            "week" => 604800,
            _ => 0,
        };
        if let (Some(n), true) = (n, seconds > 0) {
            return every(n * seconds);
        }
    }
    // "at 17:30 [on monday]", "every monday [at 9:00]", "daily at 8am".
    let (when, time) = match s.strip_prefix("at ") {
        Some(rest) => match rest.split_once(" every ").or_else(|| rest.split_once(" on ")) {
            Some((time, when)) => (when, time),
            None => ("daily", rest),
        },
        None => s.split_once(" at ").unwrap_or((s.as_str(), "0:00")),
    };
    let when = when.strip_prefix("every ").unwrap_or(when);
    let day = match when.trim_end_matches('s') {
        "day" | "daily" => Some("*".to_string()),
        "weekday" => Some("MON-FRI".into()),
        "weekend" => Some("SAT,SUN".into()),
        d => DAYS.iter().find(|n| d.len() > 3 && d.ends_with("day") && d.to_uppercase().starts_with(**n)).map(|n| n.to_string()),
    };
    match (day, clock(time)) {
        (Some(day), Some((h, m))) => Ok(format!("{} {} * * {}", m, h, day)),
        _ => Err("it isn't a schedule Damn knows, like \"every 5 minutes\", \"daily at 08:00\" or \"*/5 * * * *\"".into()),
    }
}

/// An interval as cron.
fn every(seconds: u64) -> std::result::Result<String, String> {
    if seconds < 60 {
        return Err("Cloudflare runs a cron trigger at most once a minute. Use \"every minute\" or longer (inside a durable class, `this.alarm(ms)` can come sooner)".into());
    }
    let minutes = seconds / 60;
    let step = |n: u64| if n == 1 { "*".to_string() } else { format!("*/{}", n) };
    if seconds % 60 == 0 {
        match minutes {
            m if m < 60 && 60 % m == 0 => return Ok(format!("{} * * * *", step(m))),
            m if m < 1440 && m % 60 == 0 && 1440 % m == 0 => return Ok(format!("0 {} * * *", step(m / 60))),
            1440 => return Ok("0 0 * * *".into()),
            10080 => return Ok("0 0 * * SUN".into()),
            _ => {}
        }
    }
    Err("a cron trigger follows the clock, so the time between runs has to divide an hour or a day evenly (1, 2, 3, 4, 5, 6, 10, 12, 15, 20 or 30 minutes; 1, 2, 3, 4, 6, 8 or 12 hours; a day; a week)".into())
}

/// "8:00", "17:30", "8am", "5:15 pm" as hours and minutes.
fn clock(time: &str) -> Option<(u32, u32)> {
    let t = time.trim();
    let (t, half) = match (t.strip_suffix("am"), t.strip_suffix("pm")) {
        (Some(t), _) => (t.trim_end(), Some(0)),
        (_, Some(t)) => (t.trim_end(), Some(12)),
        _ => (t, None),
    };
    let (h, m) = t.split_once(':').unwrap_or((t, "00"));
    let (mut h, m): (u32, u32) = (h.parse().ok()?, if m.len() == 2 { m.parse().ok()? } else { return None });
    match half {
        Some(12) if h < 12 => h += 12,
        Some(0) if h == 12 => h = 0,
        _ => {}
    }
    (h < 24 && m < 60).then_some((h, m))
}

/// Cron's days of the week (0 to 7, both ends Sunday) by name.
fn days(field: &str) -> Option<String> {
    if field == "*" {
        return Some("*".into());
    }
    let mut on = [false; 7];
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (r, Some(s.parse::<usize>().ok().filter(|s| *s > 0)?)),
            None => (part, None),
        };
        let (a, b) = match range.split_once('-') {
            _ if range == "*" => (0, 6),
            Some((a, b)) => (a.parse().ok()?, b.parse().ok()?),
            None => {
                let a: usize = range.parse().ok()?;
                (a, if step.is_some() { 6 } else { a })
            }
        };
        if a > 7 || b > 7 || a > b {
            return None;
        }
        for d in (a..=b).step_by(step.unwrap_or(1)) {
            on[d % 7] = true;
        }
    }
    let names: Vec<&str> = (0..7).filter(|d| on[*d]).map(|d| DAYS[d]).collect();
    Some(names.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_as_cron_lines() {
        for (spec, line) in [
            ("every minute", "* * * * *"),
            ("every 5 minutes", "*/5 * * * *"),
            ("every 120 seconds", "*/2 * * * *"),
            ("hourly", "0 * * * *"),
            ("every 6 hours", "0 */6 * * *"),
            ("daily", "0 0 * * *"),
            ("daily at 08:00", "0 8 * * *"),
            ("at 5:15 pm", "15 17 * * *"),
            ("at 10:30 on monday", "30 10 * * MON"),
            ("every wednesday", "0 0 * * WED"),
            ("weekdays at 9am", "0 9 * * MON-FRI"),
            ("weekly", "0 0 * * SUN"),
            ("*/5 * * * *", "*/5 * * * *"),
            ("0 9 * * 1-5", "0 9 * * MON,TUE,WED,THU,FRI"),
            ("0 9 * * 0", "0 9 * * SUN"),
            ("0 9 * * 5-7", "0 9 * * SUN,FRI,SAT"),
        ] {
            assert_eq!(cron(spec).as_deref(), Ok(line), "{}", spec);
        }
        assert!(cron("every 10 seconds").unwrap_err().contains("once a minute"));
        assert!(cron("every 45 minutes").unwrap_err().contains("evenly"));
        assert!(cron("every 2 weeks").is_err());
        assert!(cron("0 0 1 * 1").unwrap_err().contains("two schedules"));
        assert!(cron("now and then").unwrap_err().contains("isn't a schedule"));
    }

    #[test]
    fn the_users_part_of_wrangler_toml_stays() {
        let dir = std::env::temp_dir().join(format!("damn-wrangler-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wrangler.toml");
        std::fs::write(&path, "name = \"mine\"\n\n[vars]\nA = \"1\"\n").unwrap();
        let with = Config { crons: vec![("* * * * *".into(), vec!["every minute".into()])] };
        with.write(&dir).unwrap();
        let once = std::fs::read_to_string(&path).unwrap();
        assert!(once.starts_with("name = \"mine\"\n\n[vars]\nA = \"1\"\n") && once.contains("crons = [\"* * * * *\"]"), "{}", once);
        with.write(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), once);
        // Without its schedules, the Worker says so: Cloudflare would keep them.
        Config { crons: vec![] }.write(&dir).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("crons = []"));
        // A table the user writes is theirs.
        std::fs::write(&path, "name = \"mine\"\n[triggers]\ncrons = [\"1 2 3 4 *\"]\n").unwrap();
        with.write(&dir).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!text.contains("damn:start") && text.contains("1 2 3 4 *"), "{}", text);
    }
}
