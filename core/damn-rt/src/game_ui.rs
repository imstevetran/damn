//! A game's components (`game.ui`): menus, scores and buttons over the
//! game, written as components and drawn with the game's own shapes and
//! font.
//!
//! The program's components are classes here (as for native screens):
//! `render` gives the view tree as plain values. `game.ui(name, x, y, w?,
//! h?, props?)` renders the component, keeps each instance by its place in
//! the tree (so its `state` stays from frame to frame), lays the views out
//! with Taffy, draws them and, when the player clicked or tapped a button
//! this frame, runs its `onClick`.
//!
//! The layout rules are the same on every target (the JavaScript and Dart
//! runtimes follow them without Taffy):
//!
//! - `Column` (and `Card`, `ListView`, `Screen`) stacks its children
//!   from the top and stretches them to its width; `Row` lines them up from
//!   the left and centres them vertically. `spacing` is the gap. `justify`
//!   (start, center, end, between, around, evenly) and `align` (start,
//!   center, end, stretch) place them otherwise, as on a screen.
//! - `padding`, `width` and `height` (the outer size, padding included),
//!   `background` and `color` work on every view. A `Card` has 12 of
//!   padding and a background unless it says otherwise.
//! - `Text` is `size` (16) tall and as wide as the game's font draws it
//!   (`game.font`; the default is 0.6 of the size per letter). A `Button` is its label at 16, with 16 on each side and 10 above
//!   and below. An `Image` is its picture's size unless it's given one.
//! - A `Spacer` with a `size` takes that much along its parent; without
//!   one it takes an equal share of the room that's left.
//! - Nothing shrinks, and sizes aren't rounded.

use crate::game::{self, STATE};
use crate::value::*;
use std::cell::RefCell;
use std::collections::HashMap;
use taffy::prelude::{length as px, Display, FlexDirection, NodeId, Rect, Size, Style, TaffyMaxContent, TaffyTree};
use taffy::style::{AlignItems, JustifyContent};

/// A built-in view with its component instances resolved.
struct View {
    name: String,
    args: V,
    values: Vec<V>,
    children: Vec<View>,
    on: V,
}

thread_local! {
    /// The components on screen, by place: their class and instance.
    static INSTANCES: RefCell<HashMap<String, (String, V)>> = RefCell::new(HashMap::new());
    /// The Slider being dragged and the TextField typed into: component and
    /// place in the walk (`Menu#3`).
    static GRABBED: RefCell<Option<String>> = const { RefCell::new(None) };
    static FOCUSED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The TextFields drawn this frame (where a tap starts typing), in game pixels.
    static FIELDS: RefCell<Vec<[f64; 4]>> = const { RefCell::new(Vec::new()) };
    /// Those of the frame before, while this one is drawn.
    static FIELDS_SHOWN: RefCell<Vec<[f64; 4]>> = const { RefCell::new(Vec::new()) };
    /// The focused TextField's caret and the other end of its selection
    /// (letters from the start), and the first letter shown.
    static CARET: RefCell<(usize, usize, usize)> = const { RefCell::new((0, 0, 0)) };
}

/// Editing keys in what's typed, as the runtimes send them (a letter of
/// Unicode's private use area each, beside "\u{8}" for Backspace and "\n"
/// for Enter). Shift's own are 0x10 on.
pub mod keys {
    pub const LEFT: char = '\u{E000}';
    pub const RIGHT: char = '\u{E001}';
    pub const HOME: char = '\u{E002}';
    pub const END: char = '\u{E003}';
    pub const DELETE: char = '\u{E004}';
    pub const WORD_LEFT: char = '\u{E005}';
    pub const WORD_RIGHT: char = '\u{E006}';
    pub const SELECT_ALL: char = '\u{E020}';
    pub const COPY: char = '\u{E021}';
    pub const CUT: char = '\u{E022}';
    /// The key's code with Shift held: it moves the caret and keeps the
    /// selection's other end.
    pub fn shifted(k: char) -> char {
        char::from_u32(k as u32 + 0x10).unwrap_or(k)
    }
}

/// One edit of a text field's letters: what's typed (letters, Backspace,
/// the editing keys) at the caret, with the selection from `anchor`.
/// Gives the text copied (Ctrl+C, Ctrl+X) and whether Enter was pressed.
pub fn edit(chars: &mut Vec<char>, caret: &mut usize, anchor: &mut usize, ch: char) -> (Option<String>, bool) {
    let len = chars.len();
    *caret = (*caret).min(len);
    *anchor = (*anchor).min(len);
    let (lo, hi) = ((*caret).min(*anchor), (*caret).max(*anchor));
    let cut = |chars: &mut Vec<char>, caret: &mut usize, anchor: &mut usize| {
        chars.drain(lo..hi);
        *caret = lo;
        *anchor = lo;
    };
    let space = |c: char| c.is_whitespace();
    let word_left = |chars: &[char], mut i: usize| {
        while i > 0 && space(chars[i - 1]) {
            i -= 1;
        }
        while i > 0 && !space(chars[i - 1]) {
            i -= 1;
        }
        i
    };
    let word_right = |chars: &[char], mut i: usize| {
        while i < chars.len() && space(chars[i]) {
            i += 1;
        }
        while i < chars.len() && !space(chars[i]) {
            i += 1;
        }
        i
    };
    let code = ch as u32;
    match ch {
        '\u{8}' => {
            if lo < hi {
                cut(chars, caret, anchor);
            } else if *caret > 0 {
                chars.remove(*caret - 1);
                *caret -= 1;
                *anchor = *caret;
            }
        }
        '\n' => return (None, true),
        keys::DELETE => {
            if lo < hi {
                cut(chars, caret, anchor);
            } else if *caret < len {
                chars.remove(*caret);
            }
        }
        keys::SELECT_ALL => {
            *anchor = 0;
            *caret = len;
        }
        keys::COPY => return ((lo < hi).then(|| chars[lo..hi].iter().collect()), false),
        keys::CUT => {
            if lo < hi {
                let text: String = chars[lo..hi].iter().collect();
                cut(chars, caret, anchor);
                return (Some(text), false);
            }
        }
        _ if (0xE000..=0xE006).contains(&code) || (0xE010..=0xE016).contains(&code) => {
            let shift = code >= 0xE010;
            let k = char::from_u32(code - if shift { 0x10 } else { 0 }).unwrap_or(ch);
            let to = match k {
                // Without Shift, an arrow first lets a selection go, at its side.
                keys::LEFT if !shift && lo < hi => lo,
                keys::RIGHT if !shift && lo < hi => hi,
                keys::LEFT => caret.saturating_sub(1),
                keys::RIGHT => (*caret + 1).min(len),
                keys::HOME => 0,
                keys::END => len,
                keys::WORD_LEFT => word_left(chars, *caret),
                keys::WORD_RIGHT => word_right(chars, *caret),
                _ => *caret,
            };
            *caret = to;
            if !shift {
                *anchor = to;
            }
        }
        c if (0xE000..=0xF8FF).contains(&(c as u32)) => {}
        c => {
            if lo < hi {
                cut(chars, caret, anchor);
            }
            chars.insert(*caret, c);
            *caret += 1;
            *anchor = *caret;
        }
    }
    (None, false)
}

/// The caret's place (letters from the start) nearest x, for letters
/// shown from `from`, at `left`.
fn index_at(chars: &[char], from: usize, left: f32, x: f32) -> usize {
    let mut best = from;
    let mut gap = f32::MAX;
    for i in from..=chars.len() {
        let at = left + game::text_width(&chars[from..i].iter().collect::<String>(), 16.0);
        if (at - x).abs() < gap {
            gap = (at - x).abs();
            best = i;
        }
        if at > x {
            break;
        }
    }
    best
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

fn num(v: &V) -> Option<f32> {
    match v {
        V::Int(n) => Some(*n as f32),
        V::Float(f) => Some(*f as f32),
        _ => None,
    }
}


/// Whether a game menu's TextField has the typing (the keyboard is wanted).
pub fn typing() -> bool {
    FOCUSED.with(|f| f.borrow().is_some())
}

/// Whether (x, y), in game pixels, is on a TextField drawn last frame.
pub fn field_at(x: f64, y: f64) -> bool {
    FIELDS_SHOWN.with(|f| f.borrow().iter().any(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]))
}

/// The frame is drawn: its TextFields are the ones a tap can find.
pub fn frame_done() {
    FIELDS.with(|f| FIELDS_SHOWN.with(|s| *s.borrow_mut() = std::mem::take(&mut *f.borrow_mut())));
}

/// The component `cls` at `place`: the same instance as last frame if it
/// was there, with its new props.
fn instance(cls: &str, props: V, place: &str, seen: &mut HashMap<String, (String, V)>) -> R {
    let old = INSTANCES.with(|i| i.borrow().get(place).cloned());
    let obj = match old {
        Some((c, o)) if c == cls => {
            call_method(o.clone(), "__set_props", vec![props])?;
            o
        }
        _ => crate::screen::make(cls, props)?,
    };
    seen.insert(place.to_string(), (cls.to_string(), obj.clone()));
    call_method(obj, "render", vec![])
}

fn resolve(v: V, place: &str, seen: &mut HashMap<String, (String, V)>) -> Result<Option<View>, Ctl> {
    match text(&key(&v, "t")).as_str() {
        "comp" => {
            let cls = text(&key(&v, "cls"));
            let tree = instance(&cls, key(&v, "props"), place, seen)?;
            resolve(tree, &format!("{}.{}", place, cls), seen)
        }
        "el" => {
            let mut children = Vec::new();
            let mut keys = std::collections::HashSet::new();
            for (i, c) in iter(key(&v, "children"))?.into_iter().enumerate() {
                let at = match key(&c, "key") {
                    V::Nil => format!("{}/{}", place, i),
                    k => {
                        let name = format!("{}/#{}", place, show(&k));
                        if keys.insert(name.clone()) { name } else { format!("{}/{}", place, i) }
                    }
                };
                children.extend(resolve(c, &at, seen)?);
            }
            Ok(Some(View {
                name: text(&key(&v, "name")),
                args: key(&v, "a"),
                values: iter(key(&v, "values"))?,
                children,
                on: key(&v, "on"),
            }))
        }
        _ if matches!(v, V::Nil) => Ok(None),
        other => panic(format!("a view must be a view or a component, not `{}`", other)),
    }
}

/// Render the component `cls` with `props` into its views.
fn render(cls: &str, props: V) -> Result<Option<View>, Ctl> {
    let mut seen = HashMap::new();
    let place = format!(".{}", cls);
    let tree = instance(cls, props, &place, &mut seen)?;
    let view = resolve(tree, &format!("{}.{}", place, cls), &mut seen)?;
    // Instances of this component that aren't shown any more go.
    INSTANCES.with(|i| {
        let mut i = i.borrow_mut();
        i.retain(|p, _| !(p == &place || p.starts_with(&format!("{}.", place)) || p.starts_with(&format!("{}/", place))));
        i.extend(seen);
    });
    Ok(view)
}

const BUTTON_TEXT: f32 = 16.0;

fn is_container(name: &str) -> bool {
    matches!(name, "Column" | "Row" | "Card" | "ListView" | "Screen" | "ScrollView" | "Stack")
}

fn label(v: &View) -> String {
    match key(&v.args, "label") {
        V::Nil => v.values.first().map(text).unwrap_or_default(),
        l => text(&l),
    }
}

fn text_size(v: &View) -> f32 {
    num(&key(&v.args, "size")).unwrap_or(16.0)
}

/// border="1 #e4e4e7": its width, then its colour (a colour alone: 1 wide).
fn border(b: &V) -> Option<(f32, [f32; 4])> {
    let t = match b {
        V::Str(_) => text(b),
        _ => return None,
    };
    let parts: Vec<&str> = t.split_whitespace().collect();
    let first = parts.first()?;
    Some(match first.parse::<f32>() {
        Ok(w) => (w, game::color(&s(parts.get(1).copied().unwrap_or("#000000")))),
        Err(_) => (1.0, game::color(&s(first))),
    })
}

/// One layer of shadow="0 8 24 #1c191722": across, down, blur, spread, colour.
#[derive(Debug, PartialEq)]
struct Shadow {
    x: f32,
    y: f32,
    blur: f32,
    spread: f32,
    color: [f32; 4],
}

/// A shadow written as text: several split by commas, each `across down
/// blur spread colour` (one number is the blur, two are down and blur). One
/// inside the box (`inset`) isn't drawn in a game.
fn shadows(v: &V) -> Vec<Shadow> {
    let V::Str(t) = v else { return vec![] };
    let mut out = Vec::new();
    for layer in t.split(',') {
        let mut parts: Vec<&str> = layer.split_whitespace().collect();
        if parts.contains(&"inset") {
            continue;
        }
        let mut n: Vec<f32> = Vec::new();
        while let Some(k) = parts.first().and_then(|p| p.trim_end_matches("px").parse().ok()) {
            n.push(k);
            parts.remove(0);
        }
        let (x, y, blur, spread) = match n.len() {
            0 => continue,
            1 => (0.0, 0.0, n[0], 0.0),
            2 => (0.0, n[0], n[1], 0.0),
            3 => (n[0], n[1], n[2], 0.0),
            _ => (n[0], n[1], n[2], n[3]),
        };
        out.push(Shadow { x, y, blur: blur.max(0.0), spread, color: game::color(&s(parts.first().copied().unwrap_or("#00000033"))) });
    }
    out
}

/// A soft edge from layers, each a little smaller than the last: together
/// they reach the shadow's colour (the other runtimes draw the same ones).
fn draw_shadow(s: &Shadow, (x, y, w, h): (f32, f32, f32, f32), radius: [f32; 4]) {
    let n = if s.blur > 0.0 { (s.blur / 2.0).ceil().clamp(2.0, 12.0) } else { 1.0 };
    let each = 1.0 - (1.0 - s.color[3].min(0.999)).powf(1.0 / n);
    for i in 0..n as usize {
        let grow = s.spread + s.blur * 0.6 * (1.0 - (2.0 * i as f32 + 1.0) / n);
        let (w, h) = (w + grow * 2.0, h + grow * 2.0);
        if w > 0.0 && h > 0.0 {
            let r = radius.map(|k| (k + grow).clamp(0.0, w.min(h) / 2.0));
            game::fill_rounded(x + s.x - grow, y + s.y - grow, w, h, r, [s.color[0], s.color[1], s.color[2], each]);
        }
    }
}

/// padding={12}, or by side as in CSS: "12 20" (top and bottom, then the
/// sides), "12 20 8" (top, sides, bottom) or "12 20 8 4" (top, right,
/// bottom, left). Top, right, bottom, left.
fn padding(v: &View) -> [f32; 4] {
    let p = key(&v.args, "padding");
    if let V::Str(t) = &p {
        let n: Vec<f32> = t.split_whitespace().filter_map(|w| w.trim_end_matches("px").parse().ok()).collect();
        return match n.len() {
            1 => [n[0]; 4],
            2 => [n[0], n[1], n[0], n[1]],
            3 => [n[0], n[1], n[2], n[1]],
            4 => [n[0], n[1], n[2], n[3]],
            _ => [0.0; 4],
        };
    }
    [num(&p).unwrap_or(if v.name == "Card" { 12.0 } else { 0.0 }); 4]
}

/// A Text's lines: with a `width` it wraps at spaces to fit inside it (a
/// word longer than a line is cut).
fn lines(v: &View) -> Vec<String> {
    let t = v.values.iter().map(text).collect::<String>();
    let Some(w) = num(&key(&v.args, "width")) else { return vec![t] };
    let [_, pr, _, pl] = padding(v);
    let size = text_size(v);
    // As wide as the font draws it (game.font), with a hair to spare.
    let room = w - pl - pr + size * 0.6e-4;
    let fits = |s: &str| game::text_width(s, size) <= room;
    let mut out = Vec::new();
    for para in t.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let mut word: Vec<char> = word.chars().collect();
            while !fits(&word.iter().collect::<String>()) && word.len() > 1 {
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                let mut n = 1;
                while n < word.len() && fits(&word[..n + 1].iter().collect::<String>()) {
                    n += 1;
                }
                out.push(word[..n].iter().collect());
                word = word[n..].to_vec();
            }
            let word: String = word.into_iter().collect();
            let next = if line.is_empty() { word.clone() } else { format!("{} {}", line, word) };
            if fits(&next) || line.is_empty() {
                line = next;
            } else {
                out.push(std::mem::replace(&mut line, word));
            }
        }
        out.push(line);
    }
    out
}

/// From one line of text to the next: its size and a quarter.
fn line_gap(size: f32) -> f32 {
    size * 1.25
}

/// A Picker's options, as text.
fn picker_options(v: &View) -> Vec<String> {
    match key(&v.args, "options") {
        V::List(l) => l.to_vec().iter().map(text).collect(),
        _ => vec![],
    }
}

/// A leaf's own size, inside its padding.
fn content(v: &View) -> (f32, f32) {
    match v.name.as_str() {
        "Text" => {
            let size = text_size(v);
            let ls = lines(v);
            let widest = ls.iter().map(|l| game::text_width(l, size)).fold(0.0, f32::max);
            (widest, size + (ls.len() as f32 - 1.0) * line_gap(size))
        }
        "Button" => (game::text_width(&label(v), BUTTON_TEXT) + 32.0, BUTTON_TEXT + 20.0),
        "Slider" => (160.0, 20.0),
        "Switch" => (44.0, 24.0),
        "Picker" => {
            let size = num(&key(&v.args, "size")).unwrap_or(16.0);
            (picker_options(v).iter().map(|o| game::text_width(o, size)).fold(0.0, f32::max) + 4.0 * size, size + 20.0)
        }
        "TextField" => (160.0, 32.0),
        "Image" => {
            let src = image_name(v);
            game::image_size(&src).unwrap_or((0.0, 0.0))
        }
        _ => (0.0, 0.0),
    }
}

fn image_name(v: &View) -> String {
    match key(&v.args, "src") {
        V::Nil => v.values.first().map(text).unwrap_or_default(),
        s => text(&s),
    }
}

/// The Taffy node of `v` in a parent laid out as a column (or a row).
fn build(tree: &mut TaffyTree<(f32, f32)>, v: &View, in_column: bool) -> NodeId {
    let [pt, pr, pb, pl] = padding(v);
    let mut style = Style {
        padding: Rect { left: px(pl), right: px(pr), top: px(pt), bottom: px(pb) },
        flex_shrink: 0.0,
        ..Default::default()
    };
    if let Some(w) = num(&key(&v.args, "width")) {
        style.size.width = px(w);
    }
    if let Some(h) = num(&key(&v.args, "height")) {
        style.size.height = px(h);
    }
    if v.name == "Spacer" {
        match num(&key(&v.args, "size")) {
            Some(s) if in_column => style.size.height = px(s),
            Some(s) => style.size.width = px(s),
            None => {
                style.flex_grow = 1.0;
                style.flex_basis = px(0.0);
            }
        }
    }
    if is_container(&v.name) {
        // A ScrollView that scrolls sideways lays its views out in a row.
        let row = v.name == "Row" || (v.name == "ScrollView" && matches!(key(&v.args, "horizontal"), V::Bool(true)));
        let gap = num(&key(&v.args, "spacing")).unwrap_or(0.0);
        style.display = Display::Flex;
        style.flex_direction = if row { FlexDirection::Row } else { FlexDirection::Column };
        style.align_items = match key(&v.args, "align") {
            V::Str(a) if &*a == "start" => AlignItems::START,
            V::Str(a) if &*a == "center" => AlignItems::CENTER,
            V::Str(a) if &*a == "end" => AlignItems::END,
            V::Str(a) if &*a == "stretch" => AlignItems::STRETCH,
            _ if row => AlignItems::CENTER,
            _ => AlignItems::STRETCH,
        };
        style.justify_content = match key(&v.args, "justify") {
            V::Str(j) => match &*j {
                "center" => JustifyContent::CENTER,
                "end" => JustifyContent::END,
                "between" => JustifyContent::SPACE_BETWEEN,
                "around" => JustifyContent::SPACE_AROUND,
                "evenly" => JustifyContent::SPACE_EVENLY,
                _ => JustifyContent::START,
            },
            _ => JustifyContent::START,
        };
        style.gap = Size { width: px(gap), height: px(gap) };
        let children: Vec<NodeId> = v.children.iter().map(|c| build(tree, c, !row)).collect();
        tree.new_with_children(style, &children).expect("a layout node")
    } else {
        tree.new_leaf_with_context(style, content(v)).expect("a layout node")
    }
}

/// Where each view goes: (x, y, w, h) in the order of a walk from the root.
fn layout(v: &View, x: f32, y: f32, w: Option<f32>, h: Option<f32>) -> Vec<(f32, f32, f32, f32)> {
    let mut tree: TaffyTree<(f32, f32)> = TaffyTree::new();
    tree.disable_rounding();
    let root = build(&mut tree, v, true);
    if w.is_some() || h.is_some() {
        let mut style = tree.style(root).expect("the root").clone();
        if let Some(w) = w {
            style.size.width = px(w);
        }
        if let Some(h) = h {
            style.size.height = px(h);
        }
        tree.set_style(root, style).expect("the root");
    }
    tree.compute_layout_with_measure(root, Size::MAX_CONTENT, |inputs, _, context, style| {
        let (cw, ch) = context.map(|c| *c).unwrap_or((0.0, 0.0));
        taffy::compute_leaf_layout(inputs, style, |_, _| 0.0, |known, _| Size { width: known.width.unwrap_or(cw), height: known.height.unwrap_or(ch) })
    })
    .expect("layout");
    let mut out = Vec::new();
    fn walk(tree: &TaffyTree<(f32, f32)>, node: NodeId, at: (f32, f32), out: &mut Vec<(f32, f32, f32, f32)>) {
        let l = tree.layout(node).expect("a laid-out node");
        let (x, y) = (at.0 + l.location.x, at.1 + l.location.y);
        out.push((x, y, l.size.width, l.size.height));
        for c in tree.children(node).expect("children") {
            walk(tree, c, (x, y), out);
        }
    }
    walk(&tree, root, (x, y), &mut out);
    out
}

/// The views in walk order, with their boxes.
fn flatten<'a>(v: &'a View, out: &mut Vec<&'a View>) {
    out.push(v);
    for c in &v.children {
        flatten(c, out);
    }
}

fn opt_num(a: &[V], i: usize) -> Option<f32> {
    a.get(i).and_then(num)
}

/// A width or height: 0 (or none) means the view's own size.
fn size_arg(a: &[V], i: usize) -> Option<f32> {
    opt_num(a, i).filter(|n| *n > 0.0)
}

/// `game.ui(name, x, y, w?, h?, props?)`: draw the component `name`, and
/// run the `onClick` of the button the player pressed this frame.
pub fn ui(a: &[V]) -> R {
    let cls = text(a.first().unwrap_or(&V::Nil));
    let props = match a.get(5) {
        Some(p @ V::Rec(_)) => p.clone(),
        _ => rec(vec![]),
    };
    let Some(view) = render(&cls, props)? else { return Ok(V::Nil) };
    let boxes = layout(&view, opt_num(a, 1).unwrap_or(0.0), opt_num(a, 2).unwrap_or(0.0), size_arg(a, 3), size_arg(a, 4));
    let mut views = Vec::new();
    flatten(&view, &mut views);
    let (mouse, pressed, held) = STATE.with(|s| {
        let s = s.borrow();
        ((s.mouse.0 as f32, s.mouse.1 as f32), s.mouse_pressed, s.mouse_down)
    });
    if !held {
        GRABBED.with(|g| *g.borrow_mut() = None);
    }
    let mine = |id: &Option<String>| id.as_ref().is_some_and(|f| f.starts_with(&format!("{}#", cls)));
    let typed = if FOCUSED.with(|f| mine(&f.borrow())) { STATE.with(|s| std::mem::take(&mut s.borrow_mut().typed)) } else { String::new() };
    let inside = |b: &(f32, f32, f32, f32)| mouse.0 >= b.0 && mouse.0 < b.0 + b.2 && mouse.1 >= b.1 && mouse.1 < b.1 + b.3;
    // The last view under the pointer that answers a click (the innermost).
    let mut clicked = None;
    let (mut used, mut focus_here) = (false, false);
    let mut calls: Vec<(V, V)> = Vec::new();
    for (i, (v, b)) in views.iter().zip(&boxes).enumerate() {
        let id = format!("{}#{}", cls, i);
        let on = !matches!(key(&v.args, "enabled"), V::Bool(false));
        let answers = !matches!(key(&v.on, "onClick"), V::Nil) && on;
        if answers && inside(b) {
            clicked = Some(key(&v.on, "onClick"));
        }
        // The pointer over what answers (the innermost wins); a text cursor over a text field.
        if on && inside(b) {
            let want = match v.name.as_str() {
                "TextField" => "text",
                "Slider" | "Switch" | "Checkbox" | "Picker" => "pointer",
                _ if answers => "pointer",
                _ => "",
            };
            if !want.is_empty() {
                STATE.with(|s| s.borrow_mut().cursor_ui = want);
            }
        }
        let change = key(&v.on, "onChange");
        if matches!(v.name.as_str(), "Slider" | "Switch" | "TextField" | "Picker") && on && pressed && inside(b) {
            used = true;
            match v.name.as_str() {
                "Slider" => GRABBED.with(|g| *g.borrow_mut() = Some(id.clone())),
                "Switch" if !matches!(change, V::Nil) => calls.push((change.clone(), V::Bool(!matches!(key(&v.args, "on"), V::Bool(true))))),
                "TextField" => {
                    let before = FOCUSED.with(|f| f.borrow().as_deref() == Some(id.as_str()));
                    FOCUSED.with(|f| *f.borrow_mut() = Some(id.clone()));
                    GRABBED.with(|g| *g.borrow_mut() = Some(id.clone()));
                    focus_here = true;
                    // The caret goes where it's pressed (Shift: the selection grows to there).
                    let chars: Vec<char> = text(&key(&v.args, "value")).chars().collect();
                    let chars = if matches!(key(&v.args, "value"), V::Nil) { Vec::new() } else { chars };
                    let shift = STATE.with(|s| s.borrow().down.contains("ShiftLeft") || s.borrow().down.contains("ShiftRight"));
                    CARET.with(|c| {
                        let mut c = c.borrow_mut();
                        if !before {
                            *c = (chars.len(), chars.len(), field_from(&chars, chars.len(), b.2));
                        }
                        let at = index_at(&chars, c.2.min(chars.len()), b.0 + 8.0, mouse.0);
                        c.0 = at;
                        if !(shift && before) {
                            c.1 = at;
                        }
                    });
                }
                // A Picker in a game steps through its options: its left half back, its right half on.
                "Picker" if !matches!(change, V::Nil) => {
                    let opts = picker_options(v);
                    if !opts.is_empty() {
                        let now = text(&key(&v.args, "value"));
                        let at = opts.iter().position(|o| *o == now);
                        let next = if mouse.0 < b.0 + b.2 / 2.0 {
                            match at {
                                Some(i) if i > 0 => i - 1,
                                _ => opts.len() - 1,
                            }
                        } else {
                            at.map(|i| (i + 1) % opts.len()).unwrap_or(0)
                        };
                        calls.push((change.clone(), s(&opts[next])));
                    }
                }
                _ => {}
            }
        }
        let (bx, by, bw, bh) = *b;
        match v.name.as_str() {
            "Slider" => {
                let lo = num(&key(&v.args, "min")).unwrap_or(0.0);
                let hi = num(&key(&v.args, "max")).unwrap_or(1.0);
                let val = num(&key(&v.args, "value")).unwrap_or(lo).max(lo).min(hi);
                let grabbed = GRABBED.with(|g| g.borrow().as_deref() == Some(id.as_str()));
                if grabbed && !matches!(change, V::Nil) {
                    let raw = lo + (mouse.0 - bx - 8.0) / (bw - 16.0).max(1.0) * (hi - lo);
                    let st = num(&key(&v.args, "step")).unwrap_or(0.0);
                    let snapped = if st > 0.0 { ((lo + ((raw - lo) / st).round() * st) * 1e9).round() / 1e9 } else { raw };
                    let next = snapped.max(lo).min(hi);
                    if next != val {
                        calls.push((change.clone(), V::Float(next as f64)));
                    }
                }
                let at = bx + 8.0 + if hi > lo { (val - lo) / (hi - lo) } else { 0.0 } * (bw - 16.0);
                let cy = by + bh / 2.0;
                game::fill(bx + 8.0, cy - 2.0, bw - 16.0, 4.0, game::color(&s("#4b5563")));
                let lit = match key(&v.args, "color") {
                    V::Nil => game::color(&themed("primary", "#3b82f6")),
                    c => game::color(&c),
                };
                game::fill(bx + 8.0, cy - 2.0, at - bx - 8.0, 4.0, lit);
                disc(at, cy, 8.0, if grabbed { "#bfdbfe" } else { "#ffffff" })?;
            }
            "Picker" => {
                let fg = match key(&v.args, "color") {
                    V::Nil => game::color(&themed("text", "#e8e6f0")),
                    c => game::color(&c),
                };
                let bg = match key(&v.args, "background") {
                    V::Nil => game::color(&themed("surface", "#1f2230")),
                    c => game::color(&c),
                };
                game::fill(bx, by, bw, bh, bg);
                let size = num(&key(&v.args, "size")).unwrap_or(16.0);
                game::write("\u{2039}", bx + 10.0, by + 8.0, size, fg);
                game::write("\u{203a}", bx + bw - 10.0 - size / 2.0, by + 8.0, size, fg);
                let shown = match key(&v.args, "value") {
                    V::Nil => String::new(),
                    x => text(&x),
                };
                game::write(&shown, bx + (bw - game::text_width(&shown, size)) / 2.0, by + 8.0, size, fg);
            }
            "Switch" => {
                let lit = matches!(key(&v.args, "on"), V::Bool(true));
                let c = match (lit, key(&v.args, "color")) {
                    (false, _) => game::color(&s("#4b5563")),
                    (true, V::Nil) => game::color(&themed("primary", "#3b82f6")),
                    (true, c) => game::color(&c),
                };
                game::fill(bx, by, bw, bh, c);
                disc(if lit { bx + bw - bh / 2.0 } else { bx + bh / 2.0 }, by + bh / 2.0, bh / 2.0 - 3.0, "#ffffff")?;
            }
            "TextField" => {
                let old = match key(&v.args, "value") {
                    V::Nil => String::new(),
                    x => text(&x),
                };
                let focused = FOCUSED.with(|f| f.borrow().as_deref() == Some(id.as_str()));
                if on {
                    FIELDS.with(|f| f.borrow_mut().push([bx as f64, by as f64, bw as f64, bh as f64]));
                }
                let mut chars: Vec<char> = old.chars().collect();
                let (mut caret, mut anchor, mut from) = CARET.with(|c| *c.borrow());
                if focused {
                    // Dragged across: the selection follows the pointer.
                    if held && !pressed && GRABBED.with(|g| g.borrow().as_deref() == Some(id.as_str())) {
                        caret = index_at(&chars, from.min(chars.len()), bx + 8.0, mouse.0);
                    }
                    if on && !typed.is_empty() {
                        for ch in typed.chars() {
                            let (copied, enter) = edit(&mut chars, &mut caret, &mut anchor, ch);
                            if let Some(t) = copied {
                                let _ = crate::share::clipboard("copy", &[s(&t)]);
                            }
                            if enter {
                                let submit = key(&v.on, "onSubmit");
                                if !matches!(submit, V::Nil) {
                                    calls.push((submit, s(&chars.iter().collect::<String>())));
                                }
                            }
                        }
                        let value: String = chars.iter().collect();
                        if value != old && !matches!(change, V::Nil) {
                            calls.push((change.clone(), s(&value)));
                        }
                    }
                    caret = caret.min(chars.len());
                    anchor = anchor.min(chars.len());
                    from = scrolled(&chars, caret, from, bw);
                    CARET.with(|c| *c.borrow_mut() = (caret, anchor, from));
                }
                let bg = match key(&v.args, "background") {
                    V::Nil => game::color(&themed("surface", "#1f2230")),
                    c => game::color(&c),
                };
                game::fill(bx, by, bw, bh, bg);
                let line = if focused { themed("primary", "#3b82f6") } else { themed("border", "#4b5563") };
                game::fill(bx, by + bh - 2.0, bw, 2.0, game::color(&line));
                // What fits: from the first letter shown (the end of the
                // text when it isn't being typed into), up to the box's edge.
                let from = if focused { from } else { field_from(&chars, chars.len(), bw) };
                let mut to = from;
                while to < chars.len() && game::text_width(&chars[from..to + 1].iter().collect::<String>(), 16.0) <= bw - 16.0 + 16.0 * 0.6e-4 {
                    to += 1;
                }
                let shown: String = chars[from..to].iter().collect();
                let x_of = |i: usize| bx + 8.0 + game::text_width(&chars[from..i.max(from).min(to)].iter().collect::<String>(), 16.0);
                if focused && caret != anchor {
                    let (lo, hi) = (caret.min(anchor), caret.max(anchor));
                    let (x0, x1) = (x_of(lo), x_of(hi));
                    game::fill(x0, by + 6.0, x1 - x0, 20.0, game::color(&s(if crate::theme::role("primary").is_some() { "primary/40" } else { "#3b82f666" })));
                }
                if !shown.is_empty() {
                    let c = match key(&v.args, "color") {
                        V::Nil => game::color(&themed("text", "#e8e6f0")),
                        c => game::color(&c),
                    };
                    game::write(&shown, bx + 8.0, by + 8.0, 16.0, c);
                } else if !matches!(key(&v.args, "placeholder"), V::Nil) {
                    let all: Vec<char> = text(&key(&v.args, "placeholder")).chars().collect();
                    let mut n = 0;
                    while n < all.len() && game::text_width(&all[..n + 1].iter().collect::<String>(), 16.0) <= bw - 16.0 + 16.0 * 0.6e-4 {
                        n += 1;
                    }
                    let p: String = all[..n].iter().collect();
                    game::write(&p, bx + 8.0, by + 8.0, 16.0, game::color(&s("#6b7280")));
                }
                if focused {
                    game::fill(x_of(caret), by + 7.0, 2.0, 18.0, game::color(&s("#e8e6f0")));
                }
            }
            _ => draw_view(v, *b, answers && inside(b), held),
        }
    }
    // A press outside this component's TextField takes the typing away from it.
    if pressed && !focus_here && FOCUSED.with(|f| mine(&f.borrow())) {
        FOCUSED.with(|f| *f.borrow_mut() = None);
    }
    for (f, value) in calls {
        call(&f, vec![value])?;
    }
    if pressed && !used {
        if let Some(f) = clicked {
            call(&f, vec![V::Nil])?;
            used = true;
        }
    }
    if used {
        // One press, one click: a second game.ui this frame doesn't see it.
        STATE.with(|s| s.borrow_mut().mouse_pressed = false);
    }
    Ok(V::Nil)
}

/// The first letter a field of width `w` shows with nothing chosen yet:
/// as much of the text before the caret as fits (one letter's room kept
/// for the caret).
fn field_from(chars: &[char], caret: usize, w: f32) -> usize {
    let room = w - 16.0 - game::text_width("M", 16.0) + 16.0 * 0.6e-4;
    let mut from = caret.min(chars.len());
    while from > 0 && game::text_width(&chars[from - 1..caret].iter().collect::<String>(), 16.0) <= room {
        from -= 1;
    }
    from
}

/// The first letter shown once the caret has moved: the caret stays in
/// sight, and the field shows as much as it can.
fn scrolled(chars: &[char], caret: usize, from: usize, w: f32) -> usize {
    let room = w - 16.0 - game::text_width("M", 16.0) + 16.0 * 0.6e-4;
    let width = |a: usize, b: usize| game::text_width(&chars[a..b].iter().collect::<String>(), 16.0);
    let mut from = from.min(chars.len()).min(caret);
    while from > 0 && width(from - 1, chars.len()) <= room {
        from -= 1;
    }
    while from < caret && width(from, caret) > room {
        from += 1;
    }
    from
}

/// The theme's role when the app's theme has it (resolved when drawn), else
/// the colour views have without a theme.
fn themed(role: &str, fallback: &str) -> V {
    s(if crate::theme::role(role).is_some() { role } else { fallback })
}

/// A Button's role: its `variant`, or `"primary"`.
fn variant(v: &View) -> String {
    match key(&v.args, "variant") {
        V::Str(t) if !t.is_empty() => t.to_string(),
        _ => "primary".into(),
    }
}

/// The role of text drawn on a role's colour: `"onPrimary"`, `"onDanger"`.
fn on(role: &str) -> String {
    let mut cs = role.chars();
    match cs.next() {
        Some(c) => format!("on{}{}", c.to_uppercase(), cs.as_str()),
        None => "onPrimary".into(),
    }
}

/// A radius's corners: one number for all, or as CSS writes them
/// ("14 0 0 14": top-left, top-right, bottom-right, bottom-left).
fn corners(r: &V) -> Option<[f32; 4]> {
    if let Some(k) = num(r) {
        return Some([k; 4]);
    }
    let V::Str(t) = r else { return None };
    let n: Vec<f32> = t.split_whitespace().take(4).map(|p| p.trim_end_matches("px").parse().unwrap_or(0.0)).collect();
    match n.len() {
        0 => None,
        1 => Some([n[0]; 4]),
        2 => Some([n[0], n[1], n[0], n[1]]),
        3 => Some([n[0], n[1], n[2], n[1]]),
        _ => Some([n[0], n[1], n[2], n[3]]),
    }
}

/// The view's `radius`, else the theme's.
fn theme_radius(v: &View) -> [f32; 4] {
    corners(&key(&v.args, "radius")).or_else(|| crate::theme::value("radius").and_then(|r| num(&r)).map(|k| [k; 4])).unwrap_or([0.0; 4])
}

/// A filled circle (a Slider's knob, a Switch's dot).
fn disc(x: f32, y: f32, r: f32, c: &str) -> Result<(), Ctl> {
    game::call("circle", &[V::Float(x as f64), V::Float(y as f64), V::Float(r as f64), s(c)]).unwrap_or(Ok(V::Nil))?;
    Ok(())
}

/// `hover`: the pointer is over it and it answers a click; `held`: the mouse
/// button is down.
fn draw_view(v: &View, (x, y, w, h): (f32, f32, f32, f32), hover: bool, held: bool) {
    let bg = match (key(&v.args, "background"), v.name.as_str()) {
        (V::Nil, "Card") => Some(game::color(&themed("surface", "#24273a"))),
        (V::Nil, "Button") if matches!(key(&v.args, "enabled"), V::Bool(false)) => Some(game::color(&s("#4b5563"))),
        // `variant="danger"`: the theme's colour of that name.
        (V::Nil, "Button") => Some(game::color(&themed(&variant(v), "#3b82f6"))),
        (V::Nil, _) => None,
        (c, _) => Some(game::color(&c)),
    };
    // Anything that answers a click lightens under the pointer and darkens
    // while pressed, whatever its colour (the default blue lightens to #60a5fa).
    let bg = bg.map(|c| if !hover { c } else if held { game::shade(c, -0.12) } else { game::shade(c, 0.18) });
    // Rounded corners, a shadow under it, a line around it.
    let radius = match v.name.as_str() {
        "Card" | "Button" => theme_radius(v),
        _ => corners(&key(&v.args, "radius")).unwrap_or([0.0; 4]),
    };
    for s in shadows(&key(&v.args, "shadow")).iter().rev() {
        draw_shadow(s, (x, y, w, h), radius);
    }
    let lift = num(&key(&v.args, "shadow")).unwrap_or(0.0).clamp(0.0, 4.0);
    if lift > 0.0 {
        game::fill_rounded(x, y + lift, w, h, radius, [0.0, 0.0, 0.0, 0.08 + lift * 0.03]);
    }
    if let Some(c) = bg {
        game::fill_rounded(x, y, w, h, radius, c);
    }
    if let Some((width, c)) = border(&key(&v.args, "border")) {
        game::stroke_rounded(x, y, w, h, radius, width, c);
    }
    let [pt, pr, pb, pl] = padding(v);
    match v.name.as_str() {
        "Text" => {
            let c = match key(&v.args, "color") {
                V::Nil => game::color(&themed("text", "#e8e6f0")),
                c => game::color(&c),
            };
            let size = text_size(v);
            // align="center" (or "end"): each line in the room its box has.
            let part = match key(&v.args, "align") {
                V::Str(a) if &*a == "center" => 0.5,
                V::Str(a) if &*a == "end" || &*a == "right" => 1.0,
                _ => 0.0,
            };
            for (k, l) in lines(v).iter().enumerate() {
                let left = if part > 0.0 { (w - pl - pr - game::text_width(l, size)) * part } else { 0.0 };
                game::write(l, x + pl + left, y + pt + k as f32 * line_gap(text_size(v)), text_size(v), c);
            }
        }
        "Button" => {
            let c = match key(&v.args, "color") {
                V::Nil => game::color(&themed(&on(&variant(v)), "#ffffff")),
                c => game::color(&c),
            };
            let t = label(v);
            let tw = game::text_width(&t, BUTTON_TEXT);
            game::write(&t, x + (w - tw) / 2.0, y + (h - BUTTON_TEXT) / 2.0, BUTTON_TEXT, c);
        }
        "Image" => game::draw_image(&image_name(v), x + pl, y + pt, w - pl - pr, h - pt - pb, &text(&key(&v.args, "fit"))),
        _ => {}
    }
}

/// `game.uiLayout(name, w?, h?, props?)`: each view of the component as
/// `{view, x, y, w, h}`, from the root down (to test a layout, or to find
/// where something is). Numbers are rounded to thousandths.
pub fn ui_layout(a: &[V]) -> R {
    let cls = text(a.first().unwrap_or(&V::Nil));
    let props = match a.get(3) {
        Some(p @ V::Rec(_)) => p.clone(),
        _ => rec(vec![]),
    };
    let Some(view) = render(&cls, props)? else { return Ok(list(vec![])) };
    let boxes = layout(&view, 0.0, 0.0, size_arg(a, 1), size_arg(a, 2));
    let mut views = Vec::new();
    flatten(&view, &mut views);
    let round = |n: f32| V::Float((n as f64 * 1000.0).round() / 1000.0);
    Ok(list(
        views
            .iter()
            .zip(boxes)
            .map(|(v, (x, y, w, h))| rec(vec![("view", s(&v.name)), ("x", round(x)), ("y", round(y)), ("w", round(w)), ("h", round(h))]))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Types `keys` into a field holding `text` with the caret at its end;
    /// gives the text, the caret, the selection's other end, and what was copied.
    fn typed(text: &str, keys: &str) -> (String, usize, usize, Vec<String>) {
        let mut chars: Vec<char> = text.chars().collect();
        let (mut caret, mut anchor) = (chars.len(), chars.len());
        let mut copied = Vec::new();
        for ch in keys.chars() {
            if let (Some(t), _) = edit(&mut chars, &mut caret, &mut anchor, ch) {
                copied.push(t);
            }
        }
        (chars.into_iter().collect(), caret, anchor, copied)
    }

    #[test]
    fn a_field_edits_at_its_caret() {
        let (l, r, h, e, d) = (keys::LEFT.to_string(), keys::RIGHT.to_string(), keys::HOME.to_string(), keys::END.to_string(), keys::DELETE.to_string());
        let sl = keys::shifted(keys::LEFT).to_string();
        // Letters and Backspace where the caret is, not at the end.
        assert_eq!(typed("helo", &format!("{}l", l)), ("hello".into(), 4, 4, vec![]));
        assert_eq!(typed("hello", &format!("{}{}\u{8}", l, l)), ("helo".into(), 2, 2, vec![]));
        assert_eq!(typed("hello", &format!("{}{}", h, d)), ("ello".into(), 0, 0, vec![]));
        assert_eq!(typed("hello", &format!("{}X{}!", h, e)), ("Xhello!".into(), 7, 7, vec![]));
        assert_eq!(typed("ab", &format!("{}{}{}{}", l, l, l, r)), ("ab".into(), 1, 1, vec![]));
        // Shift+arrows select; typing replaces the selection, Backspace takes it.
        assert_eq!(typed("hello", &format!("{}{}", sl, sl)), ("hello".into(), 3, 5, vec![]));
        assert_eq!(typed("hello", &format!("{}{}p!", sl, sl)), ("help!".into(), 5, 5, vec![]));
        assert_eq!(typed("hello", &format!("{}{}\u{8}", sl, sl)), ("hel".into(), 3, 3, vec![]));
        // An arrow without Shift lets the selection go at its side.
        assert_eq!(typed("hello", &format!("{}{}{}", sl, sl, l)), ("hello".into(), 3, 3, vec![]));
        // Select all, copy, cut.
        let (all, copy, cut) = (keys::SELECT_ALL.to_string(), keys::COPY.to_string(), keys::CUT.to_string());
        assert_eq!(typed("hello", &format!("{}{}", all, copy)), ("hello".into(), 5, 0, vec!["hello".to_string()]));
        assert_eq!(typed("hello", &format!("{}{}{}", sl, sl, cut)), ("hel".into(), 3, 3, vec!["lo".to_string()]));
        assert_eq!(typed("hello", &copy), ("hello".into(), 5, 5, vec![]));
        // By words, and Shift with them.
        let wl = keys::WORD_LEFT.to_string();
        assert_eq!(typed("one two  three", &format!("{}{}", wl, wl)), ("one two  three".into(), 4, 4, vec![]));
        assert_eq!(typed("one two", &format!("{}{}", h, keys::WORD_RIGHT)), ("one two".into(), 3, 3, vec![]));
        assert_eq!(typed("one two", &format!("{}\u{8}", keys::shifted(keys::WORD_LEFT))), ("one ".into(), 4, 4, vec![]));
        // Letters past the end of Unicode's own: multi-byte ones are one letter each.
        assert_eq!(typed("日本", &format!("{}\u{8}", l)), ("本".into(), 0, 0, vec![]));
    }

    fn el(name: &str, args: Vec<(&str, V)>, values: Vec<V>, children: Vec<View>) -> View {
        View { name: name.into(), args: rec(args), values, children, on: rec(vec![]) }
    }

    #[test]
    fn text_with_a_width_wraps_and_controls_have_their_sizes() {
        // 120 wide at 16: 12 letters a line.
        let t = el("Text", vec![("width", V::Int(120))], vec![s("the quick brown fox jumps over")], vec![]);
        assert_eq!(lines(&t), vec!["the quick", "brown fox", "jumps over"]);
        // Lines are 16 apart plus a quarter: 16 + 2 * 20.
        let boxes = layout(&t, 0.0, 0.0, None, None);
        assert_eq!(boxes[0], (0.0, 0.0, 120.0, 56.0));
        // A word longer than a line is cut.
        let long = el("Text", vec![("width", V::Int(60)), ("size", V::Int(10))], vec![s("supercalifragilistic")], vec![]);
        assert_eq!(lines(&long), vec!["supercalif", "ragilistic"]);
        assert_eq!(layout(&long, 0.0, 0.0, None, None)[0], (0.0, 0.0, 60.0, 22.5));
        // Without a width it stays one line.
        assert_eq!(lines(&el("Text", vec![], vec![s("a b c")], vec![])), vec!["a b c"]);
        let row = el(
            "Row",
            vec![("spacing", V::Int(8))],
            vec![],
            vec![el("Slider", vec![], vec![], vec![]), el("Switch", vec![], vec![], vec![]), el("TextField", vec![], vec![], vec![])],
        );
        let b = layout(&row, 0.0, 0.0, None, None);
        assert_eq!((b[1].2, b[1].3), (160.0, 20.0));
        assert_eq!((b[2].2, b[2].3), (44.0, 24.0));
        assert_eq!((b[3].2, b[3].3), (160.0, 32.0));
        assert_eq!(b[0], (0.0, 0.0, 160.0 + 8.0 + 44.0 + 8.0 + 160.0, 32.0));
    }

    #[test]
    fn a_shadow_is_read_as_on_a_screen() {
        let c = |t: &str| game::color(&s(t));
        assert_eq!(shadows(&s("0 8 24 #1c191722")), vec![Shadow { x: 0.0, y: 8.0, blur: 24.0, spread: 0.0, color: c("#1c191722") }]);
        assert_eq!(shadows(&s("0 1 2 #0F1E33/6, 1 2 3 4 red")).len(), 2);
        assert_eq!(shadows(&s("inset 0 0 0 2 #fff")), vec![]);
        assert_eq!(shadows(&s("none")), vec![]);
        assert_eq!(shadows(&V::Int(2)), vec![]);
    }

    #[test]
    fn columns_stack_and_stretch_rows_centre() {
        let menu = el(
            "Column",
            vec![("padding", V::Int(10)), ("spacing", V::Int(4))],
            vec![],
            vec![
                el("Text", vec![("size", V::Int(20))], vec![s("Hi")], vec![]),
                el("Row", vec![], vec![], vec![el("Button", vec![], vec![s("Go")], vec![]), el("Spacer", vec![], vec![], vec![]), el("Text", vec![], vec![s("x")], vec![])]),
                el("Spacer", vec![("size", V::Int(6))], vec![], vec![]),
            ],
        );
        let boxes = layout(&menu, 0.0, 0.0, Some(200.0), None);
        // The column: 10 + 20 + 4 + 36 + 4 + 6 + 10 tall.
        assert_eq!(boxes[0], (0.0, 0.0, 200.0, 90.0));
        // Text: stretched to the column's inside.
        assert_eq!(boxes[1], (10.0, 10.0, 180.0, 20.0));
        // The row, then its button (2 letters: 19.2 + 32 wide).
        assert_eq!(boxes[2], (10.0, 34.0, 180.0, 36.0));
        assert!((boxes[3].2 - 51.2).abs() < 0.001 && boxes[3].0 == 10.0);
        // The spacer takes what's left, so the text ends at the row's end; centred.
        let t = boxes[5];
        assert!((t.0 + t.2 - 190.0).abs() < 0.001 && (t.1 - 44.0).abs() < 0.001, "{:?}", t);
        assert_eq!(boxes[6], (10.0, 74.0, 180.0, 6.0));
    }
}
