//! JavaScript's `Date` for code ported from JavaScript (the `js` module):
//! the ECMAScript specification's own arithmetic (MakeDay, MakeTime,
//! LocalTime, UTC), on the local time zone's offset at each instant, so a
//! port gives the dates Node gives. A date is the record
//! `{"__js": "date", "time": ms}`, its time value in milliseconds since 1970
//! (UTC), NaN when it's invalid. The JavaScript runtime keeps the same
//! record and computes with JavaScript's own `Date`.

use crate::jscompat::number;
use crate::value::*;

const MS_PER_DAY: f64 = 86_400_000.0;

/// The time value of a date, if `v` is one.
pub fn time_of(v: &V) -> Option<f64> {
    let V::Rec(r) = v else { return None };
    let r = r.borrow();
    if r.len() != 2 || &*r[0].0 != "__js" || !matches!(&r[0].1, V::Str(t) if &**t == "date") {
        return None;
    }
    Some(match &r[1].1 {
        V::Float(x) => *x,
        V::Int(n) => *n as f64,
        _ => f64::NAN,
    })
}

/// A date holding the time value `t`.
pub fn date(t: f64) -> V {
    rec(vec![("__js", s("date")), ("time", V::Float(t))])
}

fn set_time(v: &V, t: f64) {
    if let V::Rec(r) = v {
        if let Some(slot) = r.borrow_mut().get_mut(1) {
            slot.1 = V::Float(t);
        }
    }
}

// ==================== The specification's arithmetic ====================

fn day(t: f64) -> f64 {
    (t / MS_PER_DAY).floor()
}

fn time_within_day(t: f64) -> f64 {
    t.rem_euclid(MS_PER_DAY)
}

fn days_in_year(y: f64) -> f64 {
    if y % 4.0 != 0.0 {
        365.0
    } else if y % 100.0 != 0.0 {
        366.0
    } else if y % 400.0 != 0.0 {
        365.0
    } else {
        366.0
    }
}

fn day_from_year(y: f64) -> f64 {
    365.0 * (y - 1970.0) + ((y - 1969.0) / 4.0).floor() - ((y - 1901.0) / 100.0).floor() + ((y - 1601.0) / 400.0).floor()
}

fn time_from_year(y: f64) -> f64 {
    MS_PER_DAY * day_from_year(y)
}

fn year_from_time(t: f64) -> f64 {
    let mut y = (t / (MS_PER_DAY * 365.2425)).floor() + 1970.0;
    while time_from_year(y) > t {
        y -= 1.0;
    }
    while time_from_year(y + 1.0) <= t {
        y += 1.0;
    }
    y
}

/// The days before each month, in a common year.
const BEFORE: [f64; 13] = [0.0, 31.0, 59.0, 90.0, 120.0, 151.0, 181.0, 212.0, 243.0, 273.0, 304.0, 334.0, 365.0];

/// The days of the year before month `m` (0 to 11), in year `y`.
fn days_before_month(m: usize, y: f64) -> f64 {
    BEFORE[m] + if m >= 2 && days_in_year(y) == 366.0 { 1.0 } else { 0.0 }
}

fn month_from_time(t: f64) -> f64 {
    let y = year_from_time(t);
    let d = day(t) - day_from_year(y);
    (0..12).rev().find(|&m| d >= days_before_month(m, y)).unwrap_or(0) as f64
}

fn date_from_time(t: f64) -> f64 {
    let y = year_from_time(t);
    let d = day(t) - day_from_year(y);
    d - days_before_month(month_from_time(t) as usize, y) + 1.0
}

fn week_day(t: f64) -> f64 {
    (day(t) + 4.0).rem_euclid(7.0)
}

fn hour_from_time(t: f64) -> f64 {
    (t / 3_600_000.0).floor().rem_euclid(24.0)
}

fn min_from_time(t: f64) -> f64 {
    (t / 60_000.0).floor().rem_euclid(60.0)
}

fn sec_from_time(t: f64) -> f64 {
    (t / 1000.0).floor().rem_euclid(60.0)
}

fn ms_from_time(t: f64) -> f64 {
    t.rem_euclid(1000.0)
}

/// ToIntegerOrInfinity (NaN is 0).
fn integer(x: f64) -> f64 {
    if x.is_nan() {
        0.0
    } else {
        x.trunc()
    }
}

fn make_time(h: f64, m: f64, s: f64, ms: f64) -> f64 {
    if !(h.is_finite() && m.is_finite() && s.is_finite() && ms.is_finite()) {
        return f64::NAN;
    }
    integer(h) * 3_600_000.0 + integer(m) * 60_000.0 + integer(s) * 1000.0 + integer(ms)
}

fn make_day(year: f64, month: f64, date: f64) -> f64 {
    if !(year.is_finite() && month.is_finite() && date.is_finite()) {
        return f64::NAN;
    }
    let (y, m, dt) = (integer(year), integer(month), integer(date));
    let ym = y + (m / 12.0).floor();
    // Far past what a date can hold (TimeClip makes it NaN anyway).
    if ym.abs() > 400_000.0 {
        return f64::NAN;
    }
    let mn = m.rem_euclid(12.0) as usize;
    let t = time_from_year(ym) + days_before_month(mn, ym) * MS_PER_DAY;
    day(t) + dt - 1.0
}

fn make_date(day: f64, time: f64) -> f64 {
    if !(day.is_finite() && time.is_finite()) {
        return f64::NAN;
    }
    let tv = day * MS_PER_DAY + time;
    if tv.is_finite() { tv } else { f64::NAN }
}

fn time_clip(t: f64) -> f64 {
    if !t.is_finite() || t.abs() > 8.64e15 {
        return f64::NAN;
    }
    integer(t) + 0.0
}

/// The local time zone's offset from UTC at the instant `t`, in milliseconds.
fn offset(t: f64) -> f64 {
    crate::host::tz_offset_secs((t / 1000.0).floor() as i64) as f64 * 1000.0
}

fn local_time(t: f64) -> f64 {
    t + offset(t)
}

/// The instant of a local time. A local time that happens twice (when the
/// clocks go back) is the first; one that never happens (when they go
/// forward) is read with the offset before the change, as JavaScript does.
fn utc(local: f64) -> f64 {
    if !local.is_finite() {
        return f64::NAN;
    }
    let before = offset(local - MS_PER_DAY);
    let after = offset(local + MS_PER_DAY);
    let valid = |o: f64| offset(local - o) == o;
    match (valid(before), valid(after)) {
        (true, true) => (local - before).min(local - after),
        (true, false) => local - before,
        (false, true) => local - after,
        (false, false) => local - before,
    }
}

// ==================== Dates from values ====================

/// `new Date(...args)`.
pub fn construct(args: &[V]) -> V {
    let t = match args {
        [] => time_clip(crate::host::now_ms().floor()),
        [one] => match time_of(one) {
            Some(t) => t,
            None => match one {
                V::Str(text) => parse(text),
                // (A list is the text it joins to: `[2024, 1, 2]`.)
                V::List(_) => parse(&crate::jscompat::to_str(one)),
                other => time_clip(number(other)),
            },
        },
        _ => utc_or_local(args, true),
    };
    date(t)
}

/// `Date.UTC(...args)`.
pub fn utc_of(args: &[V]) -> f64 {
    if args.is_empty() {
        return f64::NAN;
    }
    utc_or_local(args, false)
}

fn utc_or_local(args: &[V], local: bool) -> f64 {
    let arg = |i: usize, default: f64| args.get(i).map_or(default, number);
    let y = number(&args[0]);
    let m = arg(1, 0.0);
    let dt = arg(2, 1.0);
    let (h, min, sec, ms) = (arg(3, 0.0), arg(4, 0.0), arg(5, 0.0), arg(6, 0.0));
    let yr = if y.is_nan() {
        y
    } else {
        let yi = integer(y);
        if (0.0..=99.0).contains(&yi) { 1900.0 + yi } else { y }
    };
    let final_date = make_date(make_day(yr, m, dt), make_time(h, min, sec, ms));
    time_clip(if local { utc(final_date) } else { final_date })
}

/// `Date.parse(text)`: the format the specification defines (ISO 8601:
/// `2024-03-10`, `2024-03-10T02:30:00.000Z`, `+002024-03-10T02:30-05:00`),
/// a date alone UTC and a date and time without an offset local time; else
/// the other forms Node reads (`March 10, 2024`, `2024-3-10 14:05`,
/// `3/10/2024`, what `toString` and `toUTCString` write), as local time
/// unless they name an offset. Other text is NaN.
pub fn parse(text: &str) -> f64 {
    parse_iso(text).or_else(|| parse_legacy(text)).unwrap_or(f64::NAN)
}

/// Node's reading of text that isn't ISO 8601: numbers and month names,
/// a time `14:05[:09[.123]]` with `am`/`pm`, and `GMT`/`UTC`/`Z` with an
/// offset (`GMT+0530`). Words it doesn't know (a weekday, the zone's name
/// in brackets) are passed over.
fn parse_legacy(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    // What's in brackets is a comment (`(Indochina Time)`).
    let mut cleaned = String::new();
    let mut depth = 0;
    for c in lower.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => cleaned.push(c),
            _ => {}
        }
    }
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (mut numbers, mut month, mut time, mut zone, mut pm): (Vec<f64>, Option<f64>, Option<(f64, f64, f64, f64)>, Option<f64>, Option<bool>) = (Vec::new(), None, None, None, None);
    let b = cleaned.as_bytes();
    let mut i = 0;
    let read_number = |i: &mut usize| -> (f64, usize) {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        (cleaned[start..*i].parse().unwrap_or(0.0), *i - start)
    };
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            let (n, _) = read_number(&mut i);
            if b.get(i) == Some(&b':') && time.is_none() {
                i += 1;
                let (m, _) = read_number(&mut i);
                let (mut sec, mut ms) = (0.0, 0.0);
                if b.get(i) == Some(&b':') {
                    i += 1;
                    sec = read_number(&mut i).0;
                    if b.get(i) == Some(&b'.') {
                        i += 1;
                        let start = i;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                        let three: String = cleaned[start..i].chars().chain("00".chars()).take(3).collect();
                        ms = three.parse().unwrap_or(0.0);
                    }
                }
                time = Some((n, m, sec, ms));
            } else {
                numbers.push(n);
            }
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            let word = &cleaned[start..i];
            match word {
                "am" | "a" => pm = Some(false),
                "pm" | "p" => pm = Some(true),
                "z" | "gmt" | "utc" | "ut" => {
                    zone = Some(0.0);
                    if matches!(b.get(i), Some(b'+') | Some(b'-')) {
                        let sign = if b[i] == b'-' { -1.0 } else { 1.0 };
                        i += 1;
                        let (n, len) = read_number(&mut i);
                        let minutes = if len <= 2 {
                            let mut mm = 0.0;
                            if b.get(i) == Some(&b':') {
                                i += 1;
                                mm = read_number(&mut i).0;
                            }
                            n * 60.0 + mm
                        } else {
                            (n / 100.0).floor() * 60.0 + n % 100.0
                        };
                        zone = Some(sign * minutes * 60_000.0);
                    }
                }
                w if w.len() >= 3 && months.iter().any(|m| w.starts_with(m)) => {
                    month = months.iter().position(|m| w.starts_with(m)).map(|p| p as f64);
                }
                // A weekday, or a word of no meaning here.
                w if ["sun", "mon", "tue", "wed", "thu", "fri", "sat"].iter().any(|d| w.starts_with(d)) => {}
                "t" if time.is_none() => {}
                _ => return None,
            }
        } else if (c == b'+' || c == b'-') && time.is_some() && zone.is_none() && numbers.len() >= 2 {
            // `14:05 +0530`: an offset after the time.
            let sign = if c == b'-' { -1.0 } else { 1.0 };
            i += 1;
            let (n, _) = read_number(&mut i);
            zone = Some(sign * ((n / 100.0).floor() * 60.0 + n % 100.0) * 60_000.0);
        } else {
            i += 1;
        }
    }
    let (y, m, d) = match (month, numbers.as_slice()) {
        // `March 10, 2024`, `10 March 2024`.
        (Some(m), [a, b]) => {
            if *a > 31.0 { (*a, m, *b) } else { (*b, m, *a) }
        }
        (None, [a, b, c]) => {
            if *a > 31.0 {
                // `2024-3-10`, `2024/03/10`.
                (*a, *b - 1.0, *c)
            } else {
                // `3/10/2024`.
                (*c, *a - 1.0, *b)
            }
        }
        _ => return None,
    };
    if !(0.0..=11.0).contains(&m) || !(1.0..=31.0).contains(&d) {
        return None;
    }
    let y = if y < 50.0 { y + 2000.0 } else if y < 100.0 { y + 1900.0 } else { y };
    let (mut h, mi, sec, ms) = time.unwrap_or((0.0, 0.0, 0.0, 0.0));
    match pm {
        Some(true) if h < 12.0 => h += 12.0,
        Some(false) if h == 12.0 => h = 0.0,
        _ => {}
    }
    if h > 24.0 || mi > 59.0 || sec > 59.0 {
        return None;
    }
    let tv = make_date(make_day(y, m, d), make_time(h, mi, sec, ms));
    Some(time_clip(match zone {
        Some(z) => tv - z,
        None => utc(tv),
    }))
}

fn parse_iso(t: &str) -> Option<f64> {
    let b = t.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize, n: usize| -> Option<f64> {
        if *i + n > b.len() || !b[*i..*i + n].iter().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let v: f64 = t[*i..*i + n].parse().ok()?;
        *i += n;
        Some(v)
    };
    let year = match b.first()? {
        b'+' | b'-' => {
            let negative = b[0] == b'-';
            i = 1;
            let y = digits(&mut i, 6)?;
            if negative && y == 0.0 {
                return None;
            }
            if negative { -y } else { y }
        }
        _ => digits(&mut i, 4)?,
    };
    let (mut month, mut dayn) = (1.0, 1.0);
    if b.get(i) == Some(&b'-') {
        i += 1;
        month = digits(&mut i, 2)?;
        if b.get(i) == Some(&b'-') {
            i += 1;
            dayn = digits(&mut i, 2)?;
        }
    }
    let (mut h, mut m, mut s, mut ms) = (0.0, 0.0, 0.0, 0.0);
    let mut has_time = false;
    let mut zone: Option<f64> = None;
    if matches!(b.get(i), Some(b'T') | Some(b't') | Some(b' ')) {
        i += 1;
        has_time = true;
        h = digits(&mut i, 2)?;
        if b.get(i) != Some(&b':') {
            return None;
        }
        i += 1;
        m = digits(&mut i, 2)?;
        if b.get(i) == Some(&b':') {
            i += 1;
            s = digits(&mut i, 2)?;
            if b.get(i) == Some(&b'.') {
                i += 1;
                let start = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                let frac = &t[start..i];
                let three: String = frac.chars().chain("00".chars()).take(3).collect();
                ms = three.parse().ok()?;
            }
        }
        match b.get(i) {
            Some(b'Z') | Some(b'z') => {
                i += 1;
                zone = Some(0.0);
            }
            Some(c @ (b'+' | b'-')) => {
                let sign = if *c == b'-' { -1.0 } else { 1.0 };
                i += 1;
                let oh = digits(&mut i, 2)?;
                if b.get(i) == Some(&b':') {
                    i += 1;
                }
                let om = digits(&mut i, 2)?;
                if oh > 23.0 || om > 59.0 {
                    return None;
                }
                zone = Some(sign * (oh * 60.0 + om) * 60_000.0);
            }
            _ => {}
        }
    }
    if i != b.len() {
        return None;
    }
    // Any day to the 31st, as Node reads it (February 30 is March 1).
    if !(1.0..=12.0).contains(&month) || !(1.0..=31.0).contains(&dayn) {
        return None;
    }
    // 24:00 is the end of the day; nothing past it.
    if h > 24.0 || m > 59.0 || s > 59.0 || (h == 24.0 && (m > 0.0 || s > 0.0 || ms > 0.0)) {
        return None;
    }
    let tv = make_date(make_day(year, month - 1.0, dayn), make_time(h, m, s, ms));
    let tv = match zone {
        Some(z) => tv - z,
        None if has_time => utc(tv),
        None => tv,
    };
    Some(time_clip(tv))
}

// ==================== Text ====================

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn year_text(y: f64) -> String {
    if y < 0.0 { format!("-{:06}", -y as i64) } else { format!("{:04}", y as i64) }
}

/// `date.toISOString()`.
pub fn iso(t: f64) -> Result<String, Ctl> {
    if t.is_nan() {
        return crate::jscompat::thrown("RangeError: Invalid time value");
    }
    let y = year_from_time(t);
    let year = if (0.0..=9999.0).contains(&y) { format!("{:04}", y as i64) } else if y < 0.0 { format!("-{:06}", -y as i64) } else { format!("+{:06}", y as i64) };
    Ok(format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year,
        month_from_time(t) as i64 + 1,
        date_from_time(t) as i64,
        hour_from_time(t) as i64,
        min_from_time(t) as i64,
        sec_from_time(t) as i64,
        ms_from_time(t) as i64
    ))
}

fn date_text(tl: f64) -> String {
    format!("{} {} {:02} {}", DAYS[week_day(tl) as usize], MONTHS[month_from_time(tl) as usize], date_from_time(tl) as i64, year_text(year_from_time(tl)))
}

fn time_text(t: f64, tl: f64) -> String {
    let off = (tl - t) / 60_000.0;
    let sign = if off < 0.0 { '-' } else { '+' };
    let a = off.abs() as i64;
    format!("{:02}:{:02}:{:02} GMT{}{:02}{:02}", hour_from_time(tl) as i64, min_from_time(tl) as i64, sec_from_time(tl) as i64, sign, a / 60, a % 60)
}

/// `String(date)`: the local date and time with its offset (Node adds the
/// zone's name in brackets, which isn't known here).
pub fn text(t: f64) -> String {
    if t.is_nan() {
        return "Invalid Date".into();
    }
    let tl = local_time(t);
    format!("{} {}", date_text(tl), time_text(t, tl))
}

// ==================== Methods ====================

/// The names of a date's methods.
pub fn is_method(name: &str) -> bool {
    matches!(
        name,
        "getTime" | "valueOf" | "getFullYear" | "getMonth" | "getDate" | "getDay" | "getHours" | "getMinutes" | "getSeconds" | "getMilliseconds"
            | "getUTCFullYear" | "getUTCMonth" | "getUTCDate" | "getUTCDay" | "getUTCHours" | "getUTCMinutes" | "getUTCSeconds" | "getUTCMilliseconds"
            | "getTimezoneOffset" | "setTime" | "setMilliseconds" | "setSeconds" | "setMinutes" | "setHours" | "setDate" | "setMonth" | "setFullYear"
            | "setUTCMilliseconds" | "setUTCSeconds" | "setUTCMinutes" | "setUTCHours" | "setUTCDate" | "setUTCMonth" | "setUTCFullYear"
            | "toISOString" | "toJSON" | "toString" | "toDateString" | "toTimeString" | "toUTCString" | "toGMTString"
    )
}

/// `d.name(...args)` of a date `d`.
pub fn method(d: &V, name: &str, a: &[V]) -> R {
    let t = time_of(d).unwrap_or(f64::NAN);
    let n = |i: usize| a.get(i).map_or(f64::NAN, number);
    // An argument that may be left out: there, or `None`.
    let opt = |i: usize| a.get(i).map(number);
    let num = |x: f64| Ok(V::Float(x));
    let local = local_time(t);
    let get = |f: fn(f64) -> f64, at: f64| if t.is_nan() { f64::NAN } else { f(at) };
    // A setter: the new time value, kept and given back.
    let set = |tv: f64| {
        let tv = time_clip(tv);
        set_time(d, tv);
        Ok(V::Float(tv))
    };
    match name {
        "getTime" | "valueOf" => num(t),
        "getFullYear" => num(get(year_from_time, local)),
        "getMonth" => num(get(month_from_time, local)),
        "getDate" => num(get(date_from_time, local)),
        "getDay" => num(get(week_day, local)),
        "getHours" => num(get(hour_from_time, local)),
        "getMinutes" => num(get(min_from_time, local)),
        "getSeconds" => num(get(sec_from_time, local)),
        "getMilliseconds" => num(get(ms_from_time, local)),
        "getUTCFullYear" => num(get(year_from_time, t)),
        "getUTCMonth" => num(get(month_from_time, t)),
        "getUTCDate" => num(get(date_from_time, t)),
        "getUTCDay" => num(get(week_day, t)),
        "getUTCHours" => num(get(hour_from_time, t)),
        "getUTCMinutes" => num(get(min_from_time, t)),
        "getUTCSeconds" => num(get(sec_from_time, t)),
        "getUTCMilliseconds" => num(get(ms_from_time, t)),
        // In whole minutes, as Node gives it (an offset of 7:06:30 is -426).
        "getTimezoneOffset" => num(if t.is_nan() { f64::NAN } else { ((t - local) / 60_000.0).trunc() }),
        "setTime" => set(n(0)),
        "setMilliseconds" | "setUTCMilliseconds" | "setSeconds" | "setUTCSeconds" | "setMinutes" | "setUTCMinutes" | "setHours" | "setUTCHours" => {
            let is_utc = name.starts_with("setUTC");
            let at = if is_utc { t } else { local };
            // The arguments, read before anything else (as JavaScript does).
            let given: Vec<f64> = (0..a.len().min(4)).map(n).collect();
            if t.is_nan() {
                return num(f64::NAN);
            }
            let (mut h, mut m, mut s, mut ms) = (hour_from_time(at), min_from_time(at), sec_from_time(at), ms_from_time(at));
            let first = match name.trim_start_matches("set").trim_start_matches("UTC") {
                "Hours" => 0,
                "Minutes" => 1,
                "Seconds" => 2,
                _ => 3,
            };
            let parts = [&mut h, &mut m, &mut s, &mut ms];
            for (k, x) in given.iter().enumerate() {
                if first + k < 4 {
                    *parts[first + k] = *x;
                }
            }
            if given.is_empty() {
                *parts[first] = f64::NAN;
            }
            let tv = make_date(day(at), make_time(h, m, s, ms));
            set(if is_utc { tv } else { utc(tv) })
        }
        "setDate" | "setUTCDate" => {
            let is_utc = name == "setUTCDate";
            let at = if is_utc { t } else { local };
            let dt = n(0);
            if t.is_nan() {
                return num(f64::NAN);
            }
            let tv = make_date(make_day(year_from_time(at), month_from_time(at), dt), time_within_day(at));
            set(if is_utc { tv } else { utc(tv) })
        }
        "setMonth" | "setUTCMonth" => {
            let is_utc = name == "setUTCMonth";
            let at = if is_utc { t } else { local };
            let (m, dt) = (n(0), opt(1));
            if t.is_nan() {
                return num(f64::NAN);
            }
            let tv = make_date(make_day(year_from_time(at), m, dt.unwrap_or_else(|| date_from_time(at))), time_within_day(at));
            set(if is_utc { tv } else { utc(tv) })
        }
        "setFullYear" | "setUTCFullYear" => {
            let is_utc = name == "setUTCFullYear";
            let at = if t.is_nan() { 0.0 } else if is_utc { t } else { local };
            let (y, m, dt) = (n(0), opt(1), opt(2));
            let tv = make_date(make_day(y, m.unwrap_or_else(|| month_from_time(at)), dt.unwrap_or_else(|| date_from_time(at))), time_within_day(at));
            set(if is_utc { tv } else { utc(tv) })
        }
        "toISOString" => Ok(string(iso(t)?)),
        "toJSON" => Ok(if t.is_finite() { string(iso(t)?) } else { crate::jscompat::null() }),
        "toString" => Ok(string(text(t))),
        "toDateString" => Ok(string(if t.is_nan() { "Invalid Date".into() } else { date_text(local) })),
        "toTimeString" => Ok(string(if t.is_nan() { "Invalid Date".into() } else { time_text(t, local) })),
        "toUTCString" | "toGMTString" => Ok(string(if t.is_nan() {
            "Invalid Date".into()
        } else {
            format!(
                "{}, {:02} {} {} {:02}:{:02}:{:02} GMT",
                DAYS[week_day(t) as usize],
                date_from_time(t) as i64,
                MONTHS[month_from_time(t) as usize],
                year_text(year_from_time(t)),
                hour_from_time(t) as i64,
                min_from_time(t) as i64,
                sec_from_time(t) as i64
            )
        })),
        other => crate::jscompat::thrown(format!("TypeError: date.{} is not a function", other)),
    }
}

/// `d.name` read as a value: the method, kept with its date.
pub fn bound(d: &V, name: &str) -> V {
    let (d, name) = (d.clone(), name.to_string());
    fun(move |args| method(&d, &name, &args))
}

/// `String(x)` for a date, else None.
pub fn as_text(v: &V) -> Option<String> {
    time_of(v).map(text)
}
