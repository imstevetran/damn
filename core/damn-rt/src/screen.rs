//! Native screens (decision 33): an app's components run here, in the
//! native build, and a host written once per platform draws what they
//! show with that platform's own widgets (SwiftUI, Jetpack Compose).
//!
//! A component is a class (its props and state are fields) whose `render`
//! gives the view tree as plain values: `{"t": "el", "name", "a", "values",
//! "children", "on"}` for a built-in view and `{"t": "comp", "cls",
//! "props"}` for a component. Instances are kept by their place in the
//! tree across renders, so their state stays.
//!
//! The host sees JSON. Each view is `{"id", "key", "type", "args",
//! "values", "children", "events"}` (`key` is its place, the same across
//! renders while the tree keeps its shape): `values` are the positional values as text,
//! `args` the named ones (`label` and `title` as text), `events` the names
//! of the events it answers. The host calls `event(id, name, value)` and
//! gets the new tree. Every answer is `{"tree": view, "out": printed}` or
//! `{"error": message, "out": printed}`.
//!
//! Time travel (development builds): each event that changes a
//! component's state is recorded with every instance before and after it,
//! and the events `$back`, `$forward` and `$goto` (value: the step) put
//! them back. Answers then carry `"history": {"at", "of", "label"}`.

use crate::modules::{json_parse, wire_stringify};
use crate::value::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type Maker = fn(V) -> R;

thread_local! {
    static MAKERS: RefCell<HashMap<&'static str, Maker>> = RefCell::new(HashMap::new());
    static SCREEN: RefCell<Option<Screen>> = RefCell::new(None);
    /// The window's shape as the host gives it (`$size`): its size in
    /// points, the safe area, the keyboard and the fold. Nothing without a
    /// window (a program on the command line).
    static SHAPE: RefCell<V> = const { RefCell::new(V::Nil) };
    /// Specs: the fold `screen.fold()` gives instead of the device's.
    static FOLD_SIM: RefCell<V> = const { RefCell::new(V::Nil) };
    /// Specs: screen.simulateWindows(true) makes openWindow say it opened one.
    static WINDOWS_SIM: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// The app is in the background (`$hidden`, or a spec's
    /// screen.simulateHidden), and what runs when it's shown again.
    static HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ON_SHOW: RefCell<Vec<(i64, V)>> = const { RefCell::new(Vec::new()) };
    /// Handlers that wait (an `async func` at an `await`): turns, carried on
    /// when the host wakes the core (`$wake`) or answers it (`$answer`).
    static WAITING: RefCell<Vec<crate::fiber::Turn>> = const { RefCell::new(Vec::new()) };
    /// What the core asks the host to do (the phone's sign-in sheet), as
    /// JSON for the next answer's `asks`, and the host's answers by id.
    static ASKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static ANSWERS: RefCell<HashMap<i64, V>> = RefCell::new(HashMap::new());
    static NEXT_ASK: std::cell::Cell<i64> = const { std::cell::Cell::new(1) };
    /// Who is told what the host says of its own accord (apphost.tell): the
    /// microphone's level, its end. By the ask's id, until the last one.
    static LISTENERS: RefCell<HashMap<i64, V>> = RefCell::new(HashMap::new());
    /// How many waiting handlers wait for an answer (the others wait for time).
    static ASKING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Ask the host for what only it can do (a phone's sign-in sheet), and wait
/// for its answer; the handler steps aside meanwhile, and the screen goes on.
/// None outside a handler's turn (nothing could carry it on).
pub fn ask_host(kind: &str, fields: Vec<(&str, V)>) -> Option<V> {
    if !crate::fiber::in_turn() {
        return None;
    }
    let id = NEXT_ASK.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    let mut all = vec![("id", V::Int(id)), ("kind", s(kind))];
    all.extend(fields);
    ASKS.with(|a| a.borrow_mut().push(wire_stringify(&rec(all))));
    ASKING.with(|n| n.set(n.get() + 1));
    crate::fiber::step_aside(Box::new(move || ANSWERS.with(|a| a.borrow().contains_key(&id))));
    ASKING.with(|n| n.set(n.get().saturating_sub(1)));
    ANSWERS.with(|a| a.borrow_mut().remove(&id))
}

/// `apphost.tell(fields, listener)`: ask the host for something and go on. The
/// listener is called with each thing it says back (`$told`), now or later,
/// until it says that was the last. Gives the ask's number.
pub fn tell_host(fields: &V, listener: V) -> i64 {
    let id = NEXT_ASK.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    if matches!(listener, V::Fun(_)) {
        LISTENERS.with(|l| l.borrow_mut().insert(id, listener));
    }
    ASKS.with(|a| a.borrow_mut().push(wire_stringify(&rec(vec![("id", V::Int(id)), ("kind", key(fields, "kind")), ("tell", fields.clone())]))));
    id
}

/// The app's id as the host gives it with the window's shape (`"app"`), for
/// return addresses on a phone; None without a host.
pub fn app_id() -> Option<String> {
    match shape("app") {
        V::Str(t) if !t.is_empty() => Some(t.to_string()),
        _ => None,
    }
}

/// A handler, run as a turn: one that waits is kept, to carry on later.
fn run_handler(f: V, value: V) -> Result<(), Ctl> {
    let (turn, done) = crate::fiber::Turn::start(move || call(&f, vec![value]));
    match done {
        Some(r) => finish(r).map(|_| ()),
        None => {
            WAITING.with(|w| w.borrow_mut().push(turn));
            Ok(())
        }
    }
}

/// The timers that are due run, and the waiting handlers that can go on do.
fn carry_on() -> Result<(), Ctl> {
    crate::timer::run_due();
    let mut waiting = WAITING.with(|w| std::mem::take(&mut *w.borrow_mut()));
    let mut failed = None;
    let mut i = 0;
    while i < waiting.len() {
        match waiting[i].poll() {
            Some(r) => {
                waiting.swap_remove(i);
                if let Err(e) = finish(r) {
                    failed.get_or_insert(e);
                }
            }
            None => i += 1,
        }
    }
    // Handlers that started while these ran wait too.
    WAITING.with(|w| {
        let mut w = w.borrow_mut();
        waiting.append(&mut w);
        *w = waiting;
    });
    failed.map_or(Ok(()), Err)
}

/// When the host should wake the core (ms): the next timer, or soon while a
/// handler waits for time; None when nothing waits.
fn wake_in() -> Option<f64> {
    let timer = crate::timer::next_wait();
    let waiting = WAITING.with(|w| w.borrow().len());
    let soon = if waiting > ASKING.with(|n| n.get()) { Some(16.0) } else { None };
    match (timer, soon) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The host tells the window's shape (a record like the `$size` event's);
/// games on a window call this each frame.
pub fn set_shape(shape: V) {
    SHAPE.with(|s| *s.borrow_mut() = shape);
}

#[cfg(all(target_arch = "wasm32", feature = "webgpu"))]
fn page_hidden() -> bool {
    web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden())
}

/// A WebGPU page hears from the browser when its tab goes and comes back
/// (phones hear from their host: `$hidden`).
fn watch_page() {
    #[cfg(all(target_arch = "wasm32", feature = "webgpu"))]
    {
        thread_local!(static WATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if WATCHING.with(|w| w.replace(true)) {
            return;
        }
        use wasm_bindgen::JsCast;
        let changed = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| set_hidden(page_hidden()));
        if let Some(d) = web_sys::window().and_then(|w| w.document()) {
            d.set_onvisibilitychange(Some(changed.as_ref().unchecked_ref()));
        }
        changed.forget();
    }
}

/// The app went to the background, or came back: then what screen.onShow
/// was given runs.
fn set_hidden(hidden: bool) {
    let was = HIDDEN.with(|h| h.replace(hidden));
    if was && !hidden {
        for (_, f) in ON_SHOW.with(|f| f.borrow().clone()) {
            if let Err(e) = finish(crate::timer::call_fn(&f)) {
                report(e);
            }
        }
    }
}

fn shape(k: &str) -> V {
    SHAPE.with(|s| key(&s.borrow(), k))
}

fn float(v: &V) -> f64 {
    match v {
        V::Int(n) => *n as f64,
        V::Float(f) => *f,
        _ => 0.0,
    }
}

/// `screen.safeArea()`: what the notch, the camera, the home bar and the
/// corners cover, in points from each edge.
fn safe_area() -> V {
    let s = shape("safe");
    let side = |k: &str| V::Float(float(&key(&s, k)));
    rec(vec![("top", side("top")), ("bottom", side("bottom")), ("left", side("left")), ("right", side("right"))])
}

thread_local! {
    // screen.simulateReducedMotion, for specs.
    static STILL: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the system is set to less motion, for a program with no host that
/// says so (a game's window): asked once. Windows doesn't say here.
fn wants_less_motion() -> bool {
    static SAID: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SAID.get_or_init(|| {
        let ask: Option<(&str, &[&str], &str)> = if cfg!(target_os = "macos") {
            Some(("/usr/bin/defaults", &["read", "com.apple.universalaccess", "reduceMotion"], "1"))
        } else if cfg!(target_os = "linux") {
            Some(("gsettings", &["get", "org.gnome.desktop.interface", "enable-animations"], "false"))
        } else {
            None
        };
        ask.and_then(|(cmd, args, yes)| std::process::Command::new(cmd).args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim() == yes)).unwrap_or(false)
    })
}

/// `screen.fold()`: how a foldable is folded. `state` is "none" (it doesn't
/// fold), "flat", "half" or "closed"; `angle` the hinge's angle in degrees
/// (180 flat), nil where the device doesn't say; `panels` how many panels
/// show (2 on a foldable open, 3 on a three-fold); `hinges` where each fold
/// lies on the screen.
fn fold() -> V {
    let f = match FOLD_SIM.with(|f| f.borrow().clone()) {
        V::Nil => shape("fold"),
        pretend => pretend,
    };
    let state = match key(&f, "state") {
        V::Str(s) if ["flat", "half", "closed"].contains(&&*s) => V::Str(s),
        _ => V::Str("none".into()),
    };
    let angle = match key(&f, "angle") {
        a @ (V::Int(_) | V::Float(_)) => V::Float(float(&a)),
        _ => V::Nil,
    };
    let hinges: Vec<V> = match key(&f, "hinges") {
        V::List(xs) => xs
            .borrow()
            .iter()
            .map(|h| rec(vec![("x", V::Float(float(&key(h, "x")))), ("y", V::Float(float(&key(h, "y")))), ("w", V::Float(float(&key(h, "w")))), ("h", V::Float(float(&key(h, "h"))))]))
            .collect(),
        _ => vec![],
    };
    let panels = match key(&f, "panels") {
        V::Int(n) if n > 0 => n,
        _ => hinges.len() as i64 + 1,
    };
    rec(vec![("state", state), ("angle", angle), ("panels", V::Int(panels)), ("hinges", list(hinges))])
}

/// `screen.simulateFold(fold)`, for specs: `screen.fold()` gives this from
/// now on: a state ("flat", "half": two panels; "closed", "none"), or a
/// record with it. Nil: the device's own again.
fn simulate_fold(f: V) -> R {
    let f = match f {
        V::Str(_) => rec(vec![("state", f)]),
        V::Nil => f,
        V::Rec(_) => f,
        _ => return panic("screen.simulateFold takes a state (\"flat\", \"half\", \"closed\", \"none\"), a record with it, or nil".to_string()),
    };
    if !matches!(f, V::Nil) {
        let state = key(&f, "state");
        match &state {
            V::Str(s) if ["flat", "half", "closed", "none"].contains(&&**s) => {
                // Opened, it shows its two panels, unless told how many.
                if matches!(key(&f, "panels"), V::Nil) && matches!(key(&f, "hinges"), V::Nil) && matches!(&**s, "flat" | "half") {
                    let given = rec(vec![("state", state.clone()), ("angle", key(&f, "angle")), ("panels", V::Int(2))]);
                    FOLD_SIM.with(|s| *s.borrow_mut() = given);
                    return Ok(V::Nil);
                }
            }
            _ => return panic(format!("screen.simulateFold: a fold is \"flat\", \"half\", \"closed\" or \"none\", not {}", show(&state))),
        }
    }
    FOLD_SIM.with(|s| *s.borrow_mut() = f);
    Ok(V::Nil)
}

/// "phone" under 600 wide, "tablet" under 1024, else "desktop" ("none"
/// without a screen), the same on every target.
fn size_kind(w: f64) -> &'static str {
    if w <= 0.0 {
        "none"
    } else if w < 600.0 {
        "phone"
    } else if w < 1024.0 {
        "tablet"
    } else {
        "desktop"
    }
}

struct Screen {
    root: &'static str,
    /// Component instances by their place in the tree: (class, object).
    instances: HashMap<String, (String, V)>,
    /// What each view of the last render answers: its `on` record, and
    /// its type and place (for time travel's labels).
    handlers: Vec<V>,
    views: Vec<(String, String)>,
    /// Time travel: on in development builds.
    history: Option<History>,
    /// The <Float>s open at the last render (by place), and the onUnavailable
    /// handlers of those that opened since: nothing floats natively yet.
    floats: std::collections::HashSet<String>,
    float_handlers: HashMap<String, V>,
    unavailable: Vec<V>,
}

type Instances = HashMap<String, (String, V)>;

struct Change {
    label: String,
    place: String,
    typing: bool,
    before: Instances,
    after: Instances,
}

#[derive(Default)]
struct History {
    changes: Vec<Change>,
    at: usize,
}

/// The most changes kept; the oldest go first.
const HISTORY_LIMIT: usize = 500;

/// A deep copy of a value, keeping shared parts shared. Functions,
/// exceptions and unique handles stay as they are.
fn copy(v: &V, seen: &mut HashMap<usize, V>) -> V {
    let id = match v {
        V::List(l) | V::Set(l) => Rc::as_ptr(l) as *const () as usize,
        V::Rec(r) => Rc::as_ptr(r) as *const () as usize,
        V::Obj(o) => Rc::as_ptr(o) as *const () as usize,
        _ => return v.clone(),
    };
    if let Some(done) = seen.get(&id) {
        return done.clone();
    }
    match v {
        V::List(l) | V::Set(l) => {
            let out = Rc::new(crate::list::ListCell::new(Vec::new()));
            let made = if matches!(v, V::Set(_)) { V::Set(out.clone()) } else { V::List(out.clone()) };
            seen.insert(id, made.clone());
            let items: Vec<V> = l.to_vec().iter().map(|x| copy(x, seen)).collect();
            out.replace(items);
            made
        }
        V::Rec(r) => {
            let out = Rc::new(RefCell::new(crate::fields::Fields::default()));
            seen.insert(id, V::Rec(out.clone()));
            let items: Vec<_> = r.borrow().iter().map(|(k, x)| (k.clone(), copy(x, seen))).collect();
            *out.borrow_mut() = items.into();
            V::Rec(out)
        }
        V::Obj(o) => {
            let made = Rc::new(Obj { ty: o.ty, fields: RefCell::new(Vec::new()) });
            seen.insert(id, V::Obj(made.clone()));
            let fields: Vec<_> = o.fields.borrow().iter().map(|(k, x)| (*k, copy(x, seen))).collect();
            *made.fields.borrow_mut() = fields;
            V::Obj(made)
        }
        _ => unreachable!(),
    }
}

/// Every instance, copied (sharing between them kept).
fn snapshot(instances: &Instances) -> Instances {
    let mut seen = HashMap::new();
    instances.iter().map(|(p, (c, o))| (p.clone(), (c.clone(), copy(o, &mut seen)))).collect()
}

/// Two snapshots hold the same state.
fn same(a: &Instances, b: &Instances) -> bool {
    a.len() == b.len() && a.iter().all(|(p, (c, o))| b.get(p).is_some_and(|(c2, o2)| c == c2 && show(o) == show(o2)))
}

/// Called by the generated code for each component.
pub fn register_component(name: &'static str, make: Maker) {
    MAKERS.with(|m| m.borrow_mut().insert(name, make));
}

/// `screen.flat(items)`: a view's children, with the lists that `if` and
/// `for` give spliced in and nothing (`nil`) left out.
pub fn module(name: &str, a: &[V]) -> Option<R> {
    Some(match name {
        "width" => Ok(V::Float(float(&shape("w")))),
        "height" => Ok(V::Float(float(&shape("h")))),
        "size" => Ok(V::Str(size_kind(float(&shape("w"))).into())),
        // A native window has no print sheet yet: it says it didn't print.
        "print" => Ok(V::Bool(false)),
        "orientation" => {
            let (w, h) = (float(&shape("w")), float(&shape("h")));
            Ok(V::Str(if w <= 0.0 { "none" } else if w > h { "landscape" } else { "portrait" }.into()))
        }
        "safeArea" => Ok(safe_area()),
        "keyboardHeight" => Ok(V::Float(float(&shape("keyboard")))),
        "reducedMotion" => Ok(V::Bool(match STILL.with(|s| s.get()) {
            Some(on) => on,
            None => match shape("still") {
                V::Bool(b) => b,
                _ => wants_less_motion(),
            },
        })),
        "simulateReducedMotion" => {
            STILL.with(|s| s.set(Some(matches!(a.first(), Some(V::Bool(true))))));
            Ok(V::Nil)
        }
        // An app, not a page in a browser tab: a WebGPU page's host says which.
        "installed" => Ok(V::Bool(match shape("installed") {
            V::Bool(b) => b,
            _ => !cfg!(target_arch = "wasm32"),
        })),
        "fold" => Ok(fold()),
        #[cfg(all(target_arch = "wasm32", feature = "webgpu"))]
        "hidden" if page_hidden() => Ok(V::Bool(true)),
        "hidden" => Ok(V::Bool(HIDDEN.with(|h| h.get()))),
        "simulateHidden" => {
            set_hidden(matches!(a.first(), Some(V::Bool(true))));
            Ok(V::Nil)
        }
        "onShow" => {
            let id = ON_SHOW.with(|f| {
                let mut f = f.borrow_mut();
                let id = f.last().map_or(1, |(n, _)| n + 1);
                f.push((id, arg(a, 0)));
                id
            });
            watch_page();
            Ok(crate::interop::function(move |_| {
                ON_SHOW.with(|f| f.borrow_mut().retain(|(n, _)| *n != id));
                V::Nil
            }))
        }
        "simulateFold" => simulate_fold(a.first().cloned().unwrap_or(V::Nil)),
        // More windows (RFC 0004): not natively yet, so it goes to the path
        // in this one, as where one window shows. Specs: simulateWindows.
        "openWindow" => {
            let p = match a.first() {
                Some(V::Str(t)) => t.to_string(),
                _ => "/".into(),
            };
            let p = if p.starts_with('/') { p } else { format!("/{}", p) };
            if WINDOWS_SIM.with(|w| w.get()) == Some(true) {
                return Some(Ok(V::Bool(true)));
            }
            match crate::nav::call("go", &[V::Str(p.as_str().into())]) {
                Ok(_) => Ok(V::Bool(false)),
                Err(e) => Err(e),
            }
        }
        "windows" => Ok(V::Int(1)),
        "closeWindow" => Ok(V::Bool(false)),
        "simulateWindows" => {
            WINDOWS_SIM.with(|w| w.set(Some(matches!(a.first(), Some(V::Bool(true))))));
            Ok(V::Nil)
        }
        "flat" => {
            let mut out = Vec::new();
            for x in iter(arg(a, 0)).ok()? {
                match x {
                    V::List(l) => out.extend(l.to_vec().into_iter()),
                    V::Nil => {}
                    other => out.push(other),
                }
            }
            Ok(list(out))
        }
        // `screen.each(items, f)`: what `for` in a view gives, spliced.
        "each" => (|| {
            let f = arg(a, 1);
            let mut out = Vec::new();
            for x in iter(arg(a, 0))? {
                match call(&f, vec![x])? {
                    V::List(l) => out.extend(l.to_vec().into_iter()),
                    other => out.push(other),
                }
            }
            Ok(list(out))
        })(),
        _ => return None,
    })
}

/// A new instance of the component `cls` (registered by the program).
pub(crate) fn make(cls: &str, props: V) -> R {
    match MAKERS.with(|m| m.borrow().get(cls).copied()) {
        Some(make) => make(props),
        None => panic(format!("there is no component `{}`", cls)),
    }
}

fn key(v: &V, k: &str) -> V {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(n, _)| n.as_ref() == k).map(|(_, x)| x.clone()).unwrap_or(V::Nil),
        _ => V::Nil,
    }
}

fn text(v: &V) -> String {
    match v {
        V::Str(t) => t.to_string(),
        other => show(other),
    }
}

impl Screen {
    /// The rendered tree of the component `cls` at `place`.
    fn instance(&mut self, cls: &str, props: V, place: &str, next: &mut HashMap<String, (String, V)>) -> R {
        let obj = match self.instances.get(place) {
            Some((c, o)) if c == cls => {
                call_method(o.clone(), "__set_props", vec![props])?;
                o.clone()
            }
            _ => {
                let make = MAKERS.with(|m| m.borrow().get(cls).copied());
                match make {
                    Some(make) => make(props)?,
                    None => return panic(format!("there is no component `{}`", cls)),
                }
            }
        };
        next.insert(place.to_string(), (cls.to_string(), obj.clone()));
        call_method(obj, "render", vec![])
    }

    fn view(&mut self, v: V, place: &str, next: &mut HashMap<String, (String, V)>, out: &mut String) -> Result<(), Ctl> {
        match text(&key(&v, "t")).as_str() {
            "comp" => {
                let cls = text(&key(&v, "cls"));
                let tree = self.instance(&cls, key(&v, "props"), place, next)?;
                self.view(tree, &format!("{}.{}", place, cls), next, out)
            }
            "el" => {
                let id = self.handlers.len();
                let on = key(&v, "on");
                if text(&key(&v, "name")) == "Float" && matches!(key(&key(&v, "a"), "open"), V::Bool(true)) {
                    self.floats.insert(place.to_string());
                    if let f @ V::Fun(_) = key(&on, "onUnavailable") {
                        self.float_handlers.insert(place.to_string(), f);
                    }
                }
                self.handlers.push(on.clone());
                self.views.push((text(&key(&v, "name")), place.to_string()));
                out.push_str(&format!(
                    "{{\"id\":{},\"key\":{},\"type\":{},\"args\":{{",
                    id,
                    json_quote(place),
                    json_quote(&text(&key(&v, "name")))
                ));
                if let V::Rec(r) = key(&v, "a") {
                    for (i, (n, x)) in r.borrow().iter().enumerate() {
                        let value = if matches!(n.as_ref(), "label" | "title") { json_quote(&text(x)) } else { wire_stringify(x) };
                        out.push_str(&format!("{}{}:{}", if i > 0 { "," } else { "" }, json_quote(n), value));
                    }
                }
                out.push_str("},\"values\":[");
                for (i, x) in iter(key(&v, "values"))?.iter().enumerate() {
                    out.push_str(&format!("{}{}", if i > 0 { "," } else { "" }, json_quote(&text(x))));
                }
                out.push_str("],\"events\":[");
                if let V::Rec(r) = &on {
                    let names: Vec<String> =
                        r.borrow().iter().filter(|(n, _)| n.as_ref() != "$bind").map(|(n, _)| json_quote(n)).collect();
                    let bound = r.borrow().iter().any(|(n, _)| n.as_ref() == "$bind");
                    let mut names = names;
                    if bound && !names.iter().any(|n| n == "\"onChange\"") {
                        names.push("\"onChange\"".into());
                    }
                    out.push_str(&names.join(","));
                }
                out.push_str("],\"children\":[");
                // A child's place: its `key` if it has one (the first of
                // equal keys; the rest by position), else its position.
                let mut seen = std::collections::HashSet::new();
                for (i, c) in iter(key(&v, "children"))?.into_iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let k = key(&c, "key");
                    let at = match k {
                        V::Nil => format!("{}/{}", place, i),
                        k => {
                            let name = format!("{}/#{}", place, show(&k));
                            if seen.insert(name.clone()) { name } else { format!("{}/{}", place, i) }
                        }
                    };
                    self.view(c, &at, next, out)?;
                }
                out.push_str("]}");
                Ok(())
            }
            other => panic(format!("a view must be a view or a component, not `{}`", other)),
        }
    }

    fn render(&mut self) -> Result<String, Ctl> {
        let out = self.render_once()?;
        // A <Float> that opened can't float here: its onUnavailable runs, and
        // the screen shows what that changed.
        let pending = std::mem::take(&mut self.unavailable);
        if pending.is_empty() {
            return Ok(out);
        }
        for f in pending {
            finish(call(&f, Vec::new()))?;
        }
        self.unavailable.clear();
        self.render_once()
    }

    fn render_once(&mut self) -> Result<String, Ctl> {
        let before = std::mem::take(&mut self.floats);
        let out = self.render_tree();
        let opened: Vec<String> = self.floats.iter().filter(|p| !before.contains(*p)).cloned().collect();
        self.unavailable = opened.iter().filter_map(|p| self.float_handlers.remove(p)).collect();
        self.float_handlers.clear();
        out
    }

    fn render_tree(&mut self) -> Result<String, Ctl> {
        self.handlers.clear();
        self.views.clear();
        let mut next = HashMap::new();
        let tree = self.instance(self.root, rec(vec![]), "", &mut next)?;
        let mut out = String::new();
        let place = format!(".{}", self.root);
        self.view(tree, &place, &mut next, &mut out)?;
        self.instances = next;
        if let Some(h) = &self.history {
            let label = h.at.checked_sub(1).map(|i| h.changes[i].label.as_str()).unwrap_or("");
            out = format!("{}\u{0}{{\"at\":{},\"of\":{},\"label\":{}}}", out, h.at, h.changes.len(), json_quote(label));
        }
        Ok(out)
    }

    /// `$back`, `$forward`, `$goto`: step through the recorded changes.
    fn travel(&mut self, event: &str, value: &V) -> Result<(), Ctl> {
        let Some(mut h) = self.history.take() else { return panic("time travel is on in development builds (`damn run`)") };
        let target = match event {
            "$back" => h.at.saturating_sub(1),
            "$forward" => (h.at + 1).min(h.changes.len()),
            "$goto" => match value {
                V::Int(n) => (*n).clamp(0, h.changes.len() as i64) as usize,
                V::Float(n) => (n.max(0.0) as usize).min(h.changes.len()),
                _ => h.at,
            },
            other => {
                self.history = Some(h);
                return panic(format!("no time travel step `{}`", other));
            }
        };
        // A snapshot is copied again as it's put back, so it stays as it was.
        if target < h.at {
            self.instances = snapshot(&h.changes[target].before);
        } else if target > h.at {
            self.instances = snapshot(&h.changes[target - 1].after);
        }
        h.at = target;
        self.history = Some(h);
        Ok(())
    }

    /// After an event's handlers: record what they changed, if anything.
    fn record(&mut self, (ty, place): (String, String), event: &str, before: Instances) {
        let after = snapshot(&self.instances);
        let Some(h) = self.history.as_mut() else { return };
        if same(&before, &after) {
            return;
        }
        // The component that shows the view: the last `.Name` in its place.
        let owner = place.rsplit_once('.').map(|(_, c)| c.split('/').next().unwrap_or("")).unwrap_or("");
        let label = format!("{}: {} {}", owner, ty, event);
        // (Nor one per tenth of a second while a video plays.)
        let typing = event == "onChange" && ty == "TextField" || event == "onTime" && ty == "Video" || event == "onScroll";
        h.changes.truncate(h.at);
        // Typing into one field is one change, not one per letter.
        if let Some(last) = h.changes.last_mut() {
            if typing && last.typing && last.place == place {
                last.after = after;
                return;
            }
        }
        h.changes.push(Change { label, place, typing, before, after });
        if h.changes.len() > HISTORY_LIMIT {
            h.changes.remove(0);
        }
        h.at = h.changes.len();
    }
}

fn message(c: Ctl) -> String {
    match c {
        Ctl::Panic(m) | Ctl::Expect(m) => m,
        Ctl::Thrown(v) => format!("uncaught {}", message_of(&v)),
        _ => "a handler ended in an unexpected way".into(),
    }
}

/// Run `f` with what it prints captured, as the host's answer.
fn answer(f: impl FnOnce() -> Result<String, Ctl>) -> String {
    let out = Rc::new(RefCell::new(String::new()));
    let sink = out.clone();
    set_writer(move |t| sink.borrow_mut().push_str(t));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    clear_writer();
    let printed = json_quote(&out.borrow());
    // `section`: nav.go("/pricing#plans") or nav.scrollTo asked for this one,
    // for the host to scroll to once it has drawn the tree; it waits for a
    // tree that has the anchor (`jump`: at once, not smoothly).
    let tree_text = match &result {
        Ok(Ok(tree)) => tree.as_str(),
        _ => "",
    };
    let mut section = crate::nav::take_section(|name| tree_text.contains(&format!("\"anchor\":{}", json_quote(name))))
        .map(|(s, smooth)| format!(",\"section\":{}{}", json_quote(&s), if smooth { "" } else { ",\"jump\":true" }))
        .unwrap_or_default();
    // `effects`: a file to offer (share.file) or something to copy, for the
    // host to do (crate::share).
    let effects = crate::share::take_effects();
    if !effects.is_empty() {
        section.push_str(&format!(",\"effects\":[{}]", effects.join(",")));
    }
    // `asks`: what the host is asked to do (it answers with `$answer`), and
    // `wake`: when to call back (`$wake`), for timers and waiting handlers.
    let asks = ASKS.with(|a| std::mem::take(&mut *a.borrow_mut()));
    if !asks.is_empty() {
        section.push_str(&format!(",\"asks\":[{}]", asks.join(",")));
    }
    if let Some(ms) = wake_in() {
        section.push_str(&format!(",\"wake\":{}", ms.ceil() as i64));
    }
    match result {
        Ok(Ok(tree)) => match tree.split_once('\u{0}') {
            // `back`: whether there's a screen to go back to (`nav`), so the
            // phone's back gesture leaves the app only from the first one.
            Some((tree, history)) => format!("{{\"tree\":{},\"out\":{},\"history\":{},\"back\":{}{}}}", tree, printed, history, crate::nav::can_go_back(), section),
            None => format!("{{\"tree\":{},\"out\":{},\"back\":{}{}}}", tree, printed, crate::nav::can_go_back(), section),
        },
        Ok(Err(c)) => format!("{{\"error\":{},\"out\":{}}}", json_quote(&message(c)), printed),
        Err(_) => format!("{{\"error\":\"the app crashed (a runtime bug)\",\"out\":{}}}", printed),
    }
}

/// The app's theme (its colours by role, font and corners), for the host.
pub fn set_theme(light: V, dark: V) {
    crate::theme::set(light, dark);
}

/// The program's top level runs, then the root component shows. The
/// answer carries the theme: `"theme": {"light": {...}, "dark": {...}}`.
pub fn start(init: fn() -> R, root: &'static str, time_travel: bool) -> String {
    let first = start_tree(init, root, time_travel);
    let (light, dark) = crate::theme::get();
    if matches!((&light, &dark), (V::Nil, V::Nil)) || !first.starts_with('{') {
        return first;
    }
    format!("{{\"theme\":{{\"light\":{},\"dark\":{}}},{}", wire_stringify(&light), wire_stringify(&dark), &first[1..])
}

fn start_tree(init: fn() -> R, root: &'static str, time_travel: bool) -> String {
    crate::share::set_host();
    answer(|| {
        finish(init())?;
        let history = if time_travel { Some(History::default()) } else { None };
        let mut screen = Screen { root, instances: HashMap::new(), handlers: Vec::new(), views: Vec::new(), history, floats: Default::default(), float_handlers: HashMap::new(), unavailable: Vec::new() };
        let tree = screen.render()?;
        SCREEN.with(|s| *s.borrow_mut() = Some(screen));
        Ok(tree)
    })
}

/// View `id` had `event` (`onClick`, `onChange`) with `value` (JSON): run
/// its handler (a bound value first), then render again.
pub fn event(id: usize, event: &str, value: &str) -> String {
    answer(|| {
        let value = json_parse(value);
        // The window's shape changed (it resized, the phone turned or
        // folded, the keyboard came up): `{"w": 390, "h": 844, "safe":
        // {"top": 59, ...}, "keyboard": 0, "fold": {"state": "half", ...}}`.
        if event == "$size" {
            set_shape(value);
            let screen = SCREEN.with(|s| s.borrow_mut().take());
            let Some(mut screen) = screen else { return panic("the screen hasn't started") };
            let tree = screen.render();
            SCREEN.with(|s| *s.borrow_mut() = Some(screen));
            return tree;
        }
        // The app went to the background (`true`) or came back.
        if event == "$hidden" {
            set_hidden(matches!(value, V::Bool(true)));
            let screen = SCREEN.with(|s| s.borrow_mut().take());
            let Some(mut screen) = screen else { return panic("the screen hasn't started") };
            let tree = screen.render();
            SCREEN.with(|s| *s.borrow_mut() = Some(screen));
            return tree;
        }
        // The phone's back gesture: back through `nav`'s screens.
        if event == "$navBack" {
            crate::nav::call("back", &[])?;
            let screen = SCREEN.with(|s| s.borrow_mut().take());
            let Some(mut screen) = screen else { return panic("the screen hasn't started") };
            let tree = screen.render();
            SCREEN.with(|s| *s.borrow_mut() = Some(screen));
            return tree;
        }
        // The host calls back (`wake`), or answers what it was asked:
        // `{"id": 2, "value": ...}`. Timers and waiting handlers go on.
        if event == "$wake" || event == "$answer" {
            if event == "$answer" {
                let id = match key(&value, "id") {
                    V::Int(n) => n,
                    V::Float(f) => f as i64,
                    _ => 0,
                };
                ANSWERS.with(|a| a.borrow_mut().insert(id, key(&value, "value")));
            }
            carry_on()?;
            let screen = SCREEN.with(|s| s.borrow_mut().take());
            let Some(mut screen) = screen else { return panic("the screen hasn't started") };
            let tree = screen.render();
            SCREEN.with(|s| *s.borrow_mut() = Some(screen));
            return tree;
        }
        // The host says something of its own accord (tell_host):
        // `{"id": 2, "value": ..., "last": false}`.
        if event == "$told" {
            let id = match key(&value, "id") {
                V::Int(n) => n,
                V::Float(f) => f as i64,
                _ => 0,
            };
            let on = if matches!(key(&value, "last"), V::Bool(true)) {
                LISTENERS.with(|l| l.borrow_mut().remove(&id))
            } else {
                LISTENERS.with(|l| l.borrow().get(&id).cloned())
            };
            if let Some(f) = on {
                run_handler(f, key(&value, "value"))?;
            }
            carry_on()?;
            let screen = SCREEN.with(|s| s.borrow_mut().take());
            let Some(mut screen) = screen else { return panic("the screen hasn't started") };
            let tree = screen.render();
            SCREEN.with(|s| *s.borrow_mut() = Some(screen));
            return tree;
        }
        if event.starts_with('$') {
            let screen = SCREEN.with(|s| s.borrow_mut().take());
            let Some(mut screen) = screen else { return panic("the screen hasn't started") };
            let moved = screen.travel(event, &value);
            let tree = moved.and_then(|_| screen.render());
            SCREEN.with(|s| *s.borrow_mut() = Some(screen));
            return tree;
        }
        let on = SCREEN.with(|s| s.borrow().as_ref().and_then(|s| s.handlers.get(id).cloned()));
        let Some(on) = on else { return panic("the screen hasn't started, or there is no such view") };
        // Time travel: the state before, and which view this was.
        let before = SCREEN.with(|s| {
            s.borrow().as_ref().filter(|s| s.history.is_some()).map(|s| (snapshot(&s.instances), s.views.get(id).cloned().unwrap_or_default()))
        });
        if event == "onChange" {
            if let f @ V::Fun(_) = key(&on, "$bind") {
                finish(call(&f, vec![value.clone()]))?;
            }
        }
        if let f @ V::Fun(_) = key(&on, event) {
            // (A Mac app says where the dropped files are.)
            let value = match event {
                "onDrop" => crate::files::from_host(&value, !matches!(key(&value, "read"), V::Bool(false))).unwrap_or(value),
                _ => value,
            };
            run_handler(f, value)?;
        }
        carry_on()?;
        let screen = SCREEN.with(|s| s.borrow_mut().take());
        let Some(mut screen) = screen else { return panic("the screen hasn't started") };
        if let Some((before, view)) = before {
            screen.record(view, event, before);
        }
        let tree = screen.render();
        SCREEN.with(|s| *s.borrow_mut() = Some(screen));
        tree
    })
}

/// A text the host owns, from the C functions below.
pub fn to_c(text: String) -> *mut std::os::raw::c_char {
    std::ffi::CString::new(text.replace('\0', "")).expect("no NUL left").into_raw()
}

/// # Safety
/// `p` is a C string from this library (or null).
pub unsafe fn from_c(p: *const std::os::raw::c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
}

/// # Safety
/// `p` came from `to_c` and isn't used after.
pub unsafe fn free_c(p: *mut std::os::raw::c_char) {
    if !p.is_null() {
        drop(std::ffi::CString::from_raw(p));
    }
}

/// Without a host: commands on standard input, one per line, each answered
/// with one line of JSON. `start`; `event <id> <name> <json value>`.
pub fn drive(init: fn() -> R, root: &'static str) {
    use std::io::BufRead;
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let mut parts = line.splitn(4, ' ');
        let reply = match parts.next() {
            Some("start") => start(init, root, true),
            Some("event") => {
                let id = parts.next().and_then(|n| n.parse().ok()).unwrap_or(usize::MAX);
                let name = parts.next().unwrap_or("onClick").to_string();
                let value = parts.next().unwrap_or("null").to_string();
                event(id, &name, &value)
            }
            Some("") | None => continue,
            Some(other) => format!("{{\"error\":{}}}", json_quote(&format!("no command `{}`", other))),
        };
        println!("{}", reply);
    }
}
