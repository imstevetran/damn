//! A record's fields, and a `dict`'s keys: in the order they were added, as
//! JavaScript keeps them. Past a few, a table says where each key is, so a
//! record of thousands of keys is filled and read as quickly as a small one.

use crate::value::{eq, Str, V};
use std::cell::RefCell;
use std::collections::HashMap;

/// Fewer than this are looked through one by one.
const INDEX_FROM: usize = 16;

#[derive(Default, Clone)]
pub struct Fields {
    items: Vec<(Str, V)>,
    /// Where each key is; none until it's asked for, and again after the
    /// fields were changed as a plain list.
    index: RefCell<Option<HashMap<Str, usize>>>,
}

impl Fields {
    pub fn place(&self, key: &str) -> Option<usize> {
        if self.items.len() < INDEX_FROM {
            return self.items.iter().position(|(k, _)| **k == *key);
        }
        let mut index = self.index.borrow_mut();
        let index = index.get_or_insert_with(|| {
            let mut all = HashMap::with_capacity(self.items.len() * 2);
            for (i, (k, _)) in self.items.iter().enumerate() {
                // (The first, should a key be there twice.)
                all.entry(k.clone()).or_insert(i);
            }
            all
        });
        index.get(key).copied()
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.place(key).map(|i| &self.items[i].1)
    }

    pub fn has(&self, key: &str) -> bool {
        self.place(key).is_some()
    }

    /// Where a new key goes: last, but a whole number (`"12"`) among those
    /// at the start, lowest first, as JavaScript keeps them (so a record is
    /// in the same order on every target).
    fn place_for(&self, key: &str) -> usize {
        let Some(n) = whole(key) else { return self.items.len() };
        // (Mostly they come in order: then it's the last.)
        if self.items.last().is_none_or(|(k, _)| whole(k).is_some_and(|k| k < n)) {
            return self.items.len();
        }
        self.items.iter().position(|(k, _)| whole(k).is_none_or(|k| k > n)).unwrap_or(self.items.len())
    }

    /// `key` is `value` now, in its place, or last when it's new.
    pub fn put(&mut self, key: &str, value: V) {
        match self.place(key) {
            Some(i) => self.items[i].1 = value,
            None => {
                let at = self.place_for(key);
                let key: Str = Str::from(key);
                if at < self.items.len() {
                    *self.index.get_mut() = None;
                    self.items.insert(at, (key, value));
                    return;
                }
                if let Some(index) = self.index.get_mut() {
                    index.insert(key.clone(), self.items.len());
                }
                self.items.push((key, value));
            }
        }
    }
}

/// The number a key is, when it's one a list could have (`"0"`, `"12"`, not `"012"`).
fn whole(key: &str) -> Option<u32> {
    let b = key.as_bytes();
    if b.is_empty() || b.len() > 10 || !b.iter().all(u8::is_ascii_digit) || (b[0] == b'0' && b.len() > 1) {
        return None;
    }
    key.parse().ok().filter(|n| *n != u32::MAX)
}

impl From<Vec<(Str, V)>> for Fields {
    fn from(mut items: Vec<(Str, V)>) -> Fields {
        if items.iter().any(|(k, _)| whole(k).is_some()) {
            items.sort_by_key(|(k, _)| whole(k).unwrap_or(u32::MAX));
        }
        Fields { items, index: RefCell::new(None) }
    }
}

impl FromIterator<(Str, V)> for Fields {
    fn from_iter<I: IntoIterator<Item = (Str, V)>>(items: I) -> Fields {
        items.into_iter().collect::<Vec<_>>().into()
    }
}

impl std::ops::Deref for Fields {
    type Target = Vec<(Str, V)>;
    fn deref(&self) -> &Vec<(Str, V)> {
        &self.items
    }
}

impl std::ops::DerefMut for Fields {
    fn deref_mut(&mut self) -> &mut Vec<(Str, V)> {
        *self.index.get_mut() = None;
        &mut self.items
    }
}

/// A key that can be looked up at once; others are compared one by one.
#[derive(PartialEq, Eq, Hash)]
enum Key {
    Str(Str),
    Int(i64),
    Bool(bool),
}

fn key(v: &V) -> Option<Key> {
    match v {
        V::Str(t) => Some(Key::Str(t.clone())),
        V::Int(n) => Some(Key::Int(*n)),
        V::Bool(b) => Some(Key::Bool(*b)),
        // 1.0 is the same key as 1.
        V::Float(x) if x.fract() == 0.0 && x.abs() < 9e18 => Some(Key::Int(*x as i64)),
        _ => None,
    }
}

/// A `dict`: keys of any kind.
#[derive(Default)]
pub struct Dict {
    /// (A removed key leaves its place empty, until half of them are.)
    items: Vec<Option<(V, V)>>,
    index: HashMap<Key, usize>,
    live: usize,
}

impl Dict {
    fn place(&self, k: &V) -> Option<usize> {
        match key(k) {
            Some(key) => self.index.get(&key).copied(),
            // (Such a key equals none of the kinds in the table.)
            None => self.items.iter().position(|x| matches!(x, Some((y, _)) if eq(y, k))),
        }
    }

    pub fn get(&self, k: &V) -> Option<&V> {
        self.items[self.place(k)?].as_ref().map(|(_, v)| v)
    }

    pub fn put(&mut self, k: V, v: V) {
        match self.place(&k) {
            Some(i) => {
                if let Some(item) = &mut self.items[i] {
                    item.1 = v;
                }
            }
            None => {
                if let Some(key) = key(&k) {
                    self.index.insert(key, self.items.len());
                }
                self.items.push(Some((k, v)));
                self.live += 1;
            }
        }
    }

    pub fn remove(&mut self, k: &V) -> bool {
        let Some(i) = self.place(k) else { return false };
        self.items[i] = None;
        self.live -= 1;
        if let Some(key) = key(k) {
            self.index.remove(&key);
        }
        if self.items.len() > 16 && self.live * 2 < self.items.len() {
            self.items.retain(|x| x.is_some());
            for (i, x) in self.items.iter().enumerate() {
                if let Some(key) = x.as_ref().and_then(|(k, _)| key(k)) {
                    self.index.insert(key, i);
                }
            }
        }
        true
    }

    pub fn iter(&self) -> impl Iterator<Item = &(V, V)> {
        self.items.iter().flatten()
    }

    pub fn len(&self) -> usize {
        self.live
    }
}
