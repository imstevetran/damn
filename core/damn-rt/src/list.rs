//! A list's items. A list of one kind of number (or of booleans) keeps them
//! packed, 8 bytes each (1 for a boolean) instead of a whole value's 24, and
//! number code (`fast.rs`) works on them where they are. What it holds is
//! the same either way: a whole number among decimals, or a text among
//! numbers, makes it a list of values again.

use crate::value::V;
use std::cell::{Ref, RefCell, RefMut};

pub enum Items {
    /// Values of any kind. `mixed`: it was looked through, and can't be packed.
    Any(Vec<V>, bool),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
    Bools(Vec<bool>),
}

/// Lists this long are packed when they're made. (A shorter one is packed
/// when number code gets it, or when it's filled by `push`.)
const PACK_FROM: usize = 16;

/// A kind of item that can be packed.
pub trait Elem: Copy + 'static {
    fn value(self) -> V;
    fn from(v: &V) -> Option<Self>;
    fn of(items: &Items) -> Option<&Vec<Self>>;
    fn of_mut(items: &mut Items) -> Option<&mut Vec<Self>>;
    fn items(v: Vec<Self>) -> Items;
}

macro_rules! elem {
    ($t:ty, $v:ident, $i:ident) => {
        impl Elem for $t {
            #[inline(always)]
            fn value(self) -> V {
                V::$v(self)
            }
            #[inline(always)]
            fn from(v: &V) -> Option<$t> {
                if let V::$v(x) = v { Some(*x) } else { None }
            }
            #[inline(always)]
            fn of(items: &Items) -> Option<&Vec<$t>> {
                if let Items::$i(v) = items { Some(v) } else { None }
            }
            #[inline(always)]
            fn of_mut(items: &mut Items) -> Option<&mut Vec<$t>> {
                if let Items::$i(v) = items { Some(v) } else { None }
            }
            fn items(v: Vec<$t>) -> Items {
                Items::$i(v)
            }
        }
    };
}
elem!(i64, Int, Ints);
elem!(f64, Float, Floats);
elem!(bool, Bool, Bools);

/// The values, each a `T`, packed; nil when one isn't.
fn packed<T: Elem>(items: &[V]) -> Option<Items> {
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    for x in items {
        out.push(T::from(x)?);
    }
    Some(T::items(out))
}

fn pack(items: Vec<V>) -> Items {
    let p = match items.first() {
        Some(V::Int(_)) => packed::<i64>(&items),
        Some(V::Float(_)) => packed::<f64>(&items),
        Some(V::Bool(_)) => packed::<bool>(&items),
        _ => return Items::Any(items, false),
    };
    p.unwrap_or(Items::Any(items, true))
}

/// `$v` bound to the items, whichever kind they are; `$one` makes a value of one.
macro_rules! each_kind {
    ($items:expr, $v:ident, $one:ident => $body:expr) => {
        match $items {
            Items::Any($v, _) => {
                #[allow(unused)]
                let $one = |x: &V| x.clone();
                $body
            }
            Items::Ints($v) => {
                #[allow(unused)]
                let $one = |x: &i64| V::Int(*x);
                $body
            }
            Items::Floats($v) => {
                #[allow(unused)]
                let $one = |x: &f64| V::Float(*x);
                $body
            }
            Items::Bools($v) => {
                #[allow(unused)]
                let $one = |x: &bool| V::Bool(*x);
                $body
            }
        }
    };
}

/// A list's items as values, for reading.
pub enum Read<'a> {
    Here(Ref<'a, Vec<V>>),
    Copy(Vec<V>),
}

impl std::ops::Deref for Read<'_> {
    type Target = Vec<V>;
    fn deref(&self) -> &Vec<V> {
        match self {
            Read::Here(v) => v,
            Read::Copy(v) => v,
        }
    }
}

pub struct ListCell {
    items: RefCell<Items>,
}

impl ListCell {
    pub fn new(items: Vec<V>) -> ListCell {
        ListCell { items: RefCell::new(if items.len() >= PACK_FROM { pack(items) } else { Items::Any(items, false) }) }
    }

    pub fn packed<T: Elem>(items: Vec<T>) -> ListCell {
        ListCell { items: RefCell::new(T::items(items)) }
    }

    pub fn len(&self) -> usize {
        each_kind!(&*self.items.borrow(), v, one => v.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn get(&self, i: usize) -> Option<V> {
        each_kind!(&*self.items.borrow(), v, one => v.get(i).map(one))
    }

    pub fn last(&self) -> Option<V> {
        each_kind!(&*self.items.borrow(), v, one => v.last().map(one))
    }

    pub fn to_vec(&self) -> Vec<V> {
        each_kind!(&*self.items.borrow(), v, one => v.iter().map(one).collect())
    }

    /// The items from `a` up to `b`, as a list of the same kind.
    pub fn slice(&self, a: usize, b: usize) -> ListCell {
        let items = match &*self.items.borrow() {
            Items::Any(v, _) => return ListCell::new(v[a..b].to_vec()),
            Items::Ints(v) => Items::Ints(v[a..b].to_vec()),
            Items::Floats(v) => Items::Floats(v[a..b].to_vec()),
            Items::Bools(v) => Items::Bools(v[a..b].to_vec()),
        };
        ListCell { items: RefCell::new(items) }
    }

    /// The items again and again, `n` times, as a list of the same kind.
    pub fn repeat(&self, n: usize) -> ListCell {
        fn times<T: Clone>(v: &[T], n: usize) -> Vec<T> {
            match v {
                [x] => vec![x.clone(); n],
                v => (0..n).flat_map(|_| v.iter().cloned()).collect(),
            }
        }
        // (Packed first, so `[0].repeat(n)` makes numbers, not values.)
        let short = match &*self.items.borrow() {
            Items::Any(v, false) => Some(pack(v.clone())),
            _ => None,
        };
        let items = match short.as_ref().unwrap_or(&*self.items.borrow()) {
            Items::Any(v, mixed) => Items::Any(times(v, n), *mixed),
            Items::Ints(v) => Items::Ints(times(v, n)),
            Items::Floats(v) => Items::Floats(times(v, n)),
            Items::Bools(v) => Items::Bools(times(v, n)),
        };
        ListCell { items: RefCell::new(items) }
    }

    /// Item `i` (which is there) becomes `x`.
    #[inline]
    pub fn set(&self, i: usize, x: V) {
        match (&mut *self.items.borrow_mut(), &x) {
            (Items::Any(v, _), _) => return v[i] = x,
            (Items::Ints(v), V::Int(n)) => return v[i] = *n,
            (Items::Floats(v), V::Float(n)) => return v[i] = *n,
            (Items::Bools(v), V::Bool(n)) => return v[i] = *n,
            _ => {}
        }
        self.borrow_mut()[i] = x;
    }

    #[inline]
    pub fn push(&self, x: V) {
        let items = &mut *self.items.borrow_mut();
        match (&mut *items, &x) {
            (Items::Ints(v), V::Int(n)) => return v.push(*n),
            (Items::Floats(v), V::Float(n)) => return v.push(*n),
            (Items::Bools(v), V::Bool(n)) => return v.push(*n),
            (Items::Any(v, _), _) if !v.is_empty() => return v.push(x),
            _ => {}
        }
        // The first item says the kind.
        if each_kind!(&*items, v, one => v.is_empty()) {
            *items = match x {
                V::Int(n) => Items::Ints(vec![n]),
                V::Float(n) => Items::Floats(vec![n]),
                V::Bool(n) => Items::Bools(vec![n]),
                x => Items::Any(vec![x], false),
            };
            return;
        }
        unpack(items);
        if let Items::Any(v, _) = items {
            v.push(x);
        }
    }

    pub fn pop(&self) -> Option<V> {
        match &mut *self.items.borrow_mut() {
            Items::Any(v, _) => v.pop(),
            Items::Ints(v) => v.pop().map(V::Int),
            Items::Floats(v) => v.pop().map(V::Float),
            Items::Bools(v) => v.pop().map(V::Bool),
        }
    }

    pub fn remove(&self, i: usize) -> V {
        match &mut *self.items.borrow_mut() {
            Items::Any(v, _) => v.remove(i),
            Items::Ints(v) => V::Int(v.remove(i)),
            Items::Floats(v) => V::Float(v.remove(i)),
            Items::Bools(v) => V::Bool(v.remove(i)),
        }
    }

    pub fn insert(&self, i: usize, x: V) {
        match (&mut *self.items.borrow_mut(), &x) {
            (Items::Ints(v), V::Int(n)) => return v.insert(i, *n),
            (Items::Floats(v), V::Float(n)) => return v.insert(i, *n),
            (Items::Bools(v), V::Bool(n)) => return v.insert(i, *n),
            _ => {}
        }
        self.borrow_mut().insert(i, x);
    }

    pub fn reverse(&self) {
        each_kind!(&mut *self.items.borrow_mut(), v, one => v.reverse())
    }

    /// These items in place of the list's own.
    pub fn replace(&self, items: Vec<V>) {
        let new = ListCell::new(items).items.into_inner();
        *self.items.borrow_mut() = new;
    }

    /// The items as values, to read (packed ones as a copy: the list stays packed).
    pub fn borrow(&self) -> Read<'_> {
        let items = self.items.borrow();
        if matches!(&*items, Items::Any(..)) {
            return Read::Here(Ref::map(items, |i| match i {
                Items::Any(v, _) => v,
                _ => unreachable!(),
            }));
        }
        drop(items);
        Read::Copy(self.to_vec())
    }

    /// Where the first item equal to `x` is.
    pub fn position(&self, x: &V) -> Option<usize> {
        let items = self.items.borrow();
        each_kind!(&*items, v, one => v.iter().position(|y| crate::value::eq(x, &one(y))))
    }

    /// The items as values, to change where they are (packed ones are unpacked).
    pub fn borrow_mut(&self) -> RefMut<'_, Vec<V>> {
        let mut items = self.items.borrow_mut();
        unpack(&mut items);
        RefMut::map(items, |i| match i {
            Items::Any(v, mixed) => {
                *mixed = false;
                v
            }
            _ => unreachable!(),
        })
    }

    /// Packs the items as `T`s, if each is one: whether they are now.
    pub fn pack_as<T: Elem>(&self) -> bool {
        let Ok(mut items) = self.items.try_borrow_mut() else { return false };
        if T::of(&items).is_some() {
            return true;
        }
        let new = match &mut *items {
            Items::Any(_, true) => return false,
            Items::Any(v, mixed) => match packed::<T>(v) {
                Some(p) => p,
                None => {
                    // Looked through once, not at each call.
                    *mixed = true;
                    return false;
                }
            },
            other => {
                if each_kind!(&*other, v, one => !v.is_empty()) {
                    return false;
                }
                T::items(Vec::new())
            }
        };
        *items = new;
        true
    }

    /// The packed items, read where they are.
    ///
    /// # Safety
    /// Nothing may change the list while the result is in use.
    #[inline(always)]
    pub unsafe fn raw<T: Elem>(&self) -> Option<&Vec<T>> {
        T::of(&*self.items.as_ptr())
    }

    /// The items of a list that isn't packed, read where they are.
    ///
    /// # Safety
    /// Nothing may change the list while the result is in use.
    #[inline(always)]
    pub unsafe fn raw_values(&self) -> Option<&Vec<V>> {
        if let Items::Any(v, _) = &*self.items.as_ptr() { Some(v) } else { None }
    }

    /// # Safety
    /// Nothing else may use the list's items while the result is in use.
    #[inline(always)]
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn raw_mut<T: Elem>(&self) -> Option<&mut Vec<T>> {
        T::of_mut(&mut *self.items.as_ptr())
    }
}

fn unpack(items: &mut Items) {
    let v: Vec<V> = match items {
        Items::Any(..) => return,
        Items::Ints(v) => v.iter().map(|x| V::Int(*x)).collect(),
        Items::Floats(v) => v.iter().map(|x| V::Float(*x)).collect(),
        Items::Bools(v) => v.iter().map(|x| V::Bool(*x)).collect(),
    };
    *items = Items::Any(v, false);
}
