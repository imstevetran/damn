//! Typed fast paths: functions of whole numbers, decimals and booleans run on
//! `i64`, `f64` and `bool` directly, with the same checks (and messages) as
//! the operations on values.

use crate::value::{Ctl, V};

pub type F<T> = Result<T, Ctl>;

#[cold]
fn too_big(x: i64, op: &str, y: i64) -> Ctl {
    Ctl::Panic(format!("whole number too big: {} {} {}", x, op, y))
}

#[inline]
pub fn iadd(x: i64, y: i64) -> F<i64> {
    x.checked_add(y).ok_or_else(|| too_big(x, "+", y))
}
#[inline]
pub fn isub(x: i64, y: i64) -> F<i64> {
    x.checked_sub(y).ok_or_else(|| too_big(x, "-", y))
}
#[inline]
pub fn imul(x: i64, y: i64) -> F<i64> {
    x.checked_mul(y).ok_or_else(|| too_big(x, "*", y))
}
#[inline]
pub fn idiv(x: i64, y: i64) -> F<i64> {
    if y == 0 {
        return Err(Ctl::Panic("division by zero".into()));
    }
    Ok(x.wrapping_div(y))
}
#[inline]
pub fn irem(x: i64, y: i64) -> F<i64> {
    if y == 0 {
        return Err(Ctl::Panic("division by zero".into()));
    }
    Ok(x.wrapping_rem(y))
}
#[inline]
pub fn ineg(x: i64) -> F<i64> {
    x.checked_neg().ok_or_else(|| Ctl::Panic(format!("whole number too big: -{}", x)))
}

#[inline]
pub fn iabs(x: i64) -> F<i64> {
    x.checked_abs().ok_or_else(|| Ctl::Panic(format!("whole number too big: abs of {}", x)))
}
/// `a.min(b)` / `a.max(b)`, as on values (`b` only when it's smaller / larger).
#[inline]
pub fn fmin(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}
#[inline]
pub fn fmax(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}
pub use crate::value::whole;

/// A value passed to a fast function's `Int` parameter.
pub fn arg_int(v: V, f: &str, p: &str) -> F<i64> {
    match v {
        V::Int(n) => Ok(n),
        V::Float(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => Ok(x as i64),
        v => Err(Ctl::Panic(format!("{}: `{}` must be an Int, not a {}", f, p, crate::value::type_name(&v)))),
    }
}
/// A value passed to a fast function's `Float` parameter (a whole number is
/// widened, as in arithmetic).
pub fn arg_float(v: V, f: &str, p: &str) -> F<f64> {
    match v {
        V::Float(x) => Ok(x),
        V::Int(n) => Ok(n as f64),
        v => Err(Ctl::Panic(format!("{}: `{}` must be a Float, not a {}", f, p, crate::value::type_name(&v)))),
    }
}
pub fn arg_bool(v: V, f: &str, p: &str) -> F<bool> {
    match v {
        V::Bool(b) => Ok(b),
        v => Err(Ctl::Panic(format!("{}: `{}` must be a Bool, not a {}", f, p, crate::value::type_name(&v)))),
    }
}

// ---------- bits (modules.rs has the same checks) ----------

#[cold]
#[inline(never)]
fn places(what: &str, high: i64, n: i64) -> Ctl {
    Ctl::Panic(if n == 0 { format!("{} is from 1 to {}, not 0", what, high) } else { format!("{} is from 0 to {}, not {}", what, high, n) })
}

#[inline(always)]
pub fn shl(a: i64, n: i64) -> F<i64> {
    if (0..64).contains(&n) { Ok(a << n) } else { Err(places("a shift", 63, n)) }
}

#[inline(always)]
pub fn shr(a: i64, n: i64) -> F<i64> {
    if (0..64).contains(&n) { Ok(a >> n) } else { Err(places("a shift", 63, n)) }
}

#[inline(always)]
pub fn signed(a: i64, width: i64) -> F<i64> {
    if (1..=64).contains(&width) { Ok((a << (64 - width)) >> (64 - width)) } else { Err(places("a width in bits", 64, width)) }
}

// ---------- lists ----------

use crate::list::ListCell;
pub use crate::list::Elem;
use std::rc::Rc;

/// A list of numbers (or booleans) in number code. The function that takes
/// it from the rest of the program packs it (`take`), and number code keeps
/// it packed as it was: every name for the list sees each change.
pub type L = Rc<ListCell>;

/// A list whose length nothing changes while the function runs (neither it
/// nor what it calls adds to a list): its items' place, for quick reads and
/// writes. Two names for one list give the same place.
pub struct At<T>(*mut T, usize);
impl<T> Clone for At<T> {
    #[inline(always)]
    fn clone(&self) -> At<T> {
        *self
    }
}
impl<T> Copy for At<T> {}

#[cold]
#[inline(never)]
fn outside(i: i64, n: usize) -> Ctl {
    Ctl::Panic(format!("position {} is outside the list (it has {} items)", i, n))
}

#[cold]
#[inline(never)]
fn not_packed() -> Ctl {
    Ctl::Panic("a list changed its kind in number code (a bug in Damn)".into())
}

/// The list in `v`, packed as `T`s, if number code can have it: it's a list,
/// each item is a `T`, and nothing has sealed it or is walking it.
#[inline]
pub fn take<T: Elem>(v: &V) -> Option<L> {
    match v {
        V::List(l) if l.pack_as::<T>() && crate::value::open_to_change(v) => Some(l.clone()),
        _ => None,
    }
}

/// Whether the list is still packed as `T`s (an empty one, given for two
/// parameters, may have become the other's kind).
#[inline]
pub fn still<T: Elem>(l: &L) -> bool {
    // Nothing else runs here.
    unsafe { l.raw::<T>() }.is_some()
}

/// Numbers and booleans given to a function that also has a usual version.
#[inline]
pub fn try_int(v: &V) -> Option<i64> {
    if let V::Int(n) = v { Some(*n) } else { None }
}
#[inline]
pub fn try_float(v: &V) -> Option<f64> {
    if let V::Float(x) = v { Some(*x) } else { None }
}
#[inline]
pub fn try_bool(v: &V) -> Option<bool> {
    if let V::Bool(b) = v { Some(*b) } else { None }
}

pub fn new_list<T: Elem>(items: Vec<T>) -> L {
    Rc::new(ListCell::packed(items))
}

#[inline(always)]
pub fn at<T: Elem>(l: &L) -> At<T> {
    match unsafe { l.raw_mut::<T>() } {
        Some(v) => At(v.as_mut_ptr(), v.len()),
        None => At(std::ptr::NonNull::dangling().as_ptr(), 0),
    }
}

impl<T: Copy> At<T> {
    #[inline(always)]
    pub fn get(self, i: i64) -> F<T> {
        // (A negative position is a huge one here.)
        if (i as u64) < self.1 as u64 { Ok(unsafe { *self.0.add(i as usize) }) } else { Err(outside(i, self.1)) }
    }
    #[inline(always)]
    pub fn set(self, i: i64, x: T) -> F<()> {
        if (i as u64) < self.1 as u64 {
            unsafe { *self.0.add(i as usize) = x };
            Ok(())
        } else {
            Err(outside(i, self.1))
        }
    }
    #[inline(always)]
    pub fn len(self) -> i64 {
        self.1 as i64
    }
    /// The items a `for` walks: the ones there when it starts.
    pub fn items(self) -> Vec<T> {
        unsafe { std::slice::from_raw_parts(self.0, self.1) }.to_vec()
    }
}

#[inline(always)]
pub fn lget<T: Elem>(l: &L, i: i64) -> F<T> {
    match unsafe { l.raw::<T>() } {
        Some(v) => match v.get(i as usize) {
            Some(x) if i >= 0 => Ok(*x),
            _ => Err(outside(i, v.len())),
        },
        None => Err(not_packed()),
    }
}

#[inline(always)]
pub fn lset<T: Elem>(l: &L, i: i64, x: T) -> F<()> {
    match unsafe { l.raw_mut::<T>() } {
        Some(v) => {
            let n = v.len();
            match v.get_mut(i as usize) {
                Some(slot) if i >= 0 => {
                    *slot = x;
                    Ok(())
                }
                _ => Err(outside(i, n)),
            }
        }
        None => Err(not_packed()),
    }
}

#[inline(always)]
pub fn lpush<T: Elem>(l: &L, x: T) -> F<()> {
    match unsafe { l.raw_mut::<T>() } {
        Some(v) => {
            v.push(x);
            Ok(())
        }
        None => Err(not_packed()),
    }
}

#[inline(always)]
pub fn llen<T: Elem>(l: &L) -> i64 {
    unsafe { l.raw::<T>() }.map(|v| v.len()).unwrap_or(0) as i64
}

/// `xs.repeat(n)`: `[0].repeat(n)` is a list of n zeros, made at once.
pub fn lrepeat(l: &L, n: i64) -> L {
    Rc::new(l.repeat(n.max(0) as usize))
}

pub fn litems<T: Elem>(l: &L) -> Vec<T> {
    unsafe { l.raw::<T>() }.cloned().unwrap_or_default()
}

// ---------- lists of lists (made in number code, each row packed) ----------

pub fn new_rows(rows: Vec<L>) -> L {
    Rc::new(ListCell::new(rows.into_iter().map(V::List).collect()))
}

/// Row `i`, where it is (nothing changes the list of rows while it's read).
#[inline(always)]
pub fn row(l: &L, i: i64) -> F<&L> {
    match unsafe { l.raw_values() }.and_then(|v| if i < 0 { None } else { v.get(i as usize) }) {
        Some(V::List(r)) => Ok(r),
        Some(_) => Err(not_packed()),
        None => Err(outside(i, l.len())),
    }
}

#[inline]
pub fn set_row(l: &L, i: i64, r: L) -> F<()> {
    if i < 0 || i as usize >= l.len() {
        return Err(outside(i, l.len()));
    }
    l.set(i as usize, V::List(r));
    Ok(())
}

#[inline]
pub fn push_row(l: &L, r: L) {
    l.push(V::List(r));
}

/// The rows a `for` walks: the ones there when it starts.
pub fn rows(l: &L) -> Vec<L> {
    l.to_vec().into_iter().filter_map(|v| if let V::List(r) = v { Some(r) } else { None }).collect()
}
