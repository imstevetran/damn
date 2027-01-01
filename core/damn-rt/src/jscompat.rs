//! The `js` module: JavaScript's meaning for code ported from JavaScript
//! (`damn port-js`). A port keeps the library's behaviour exactly, so
//! where Damn and JavaScript differ (`+` on text and numbers, `/`,
//! truthiness, how numbers print) the port calls these. Every target
//! implements the same functions with the same results.

use crate::value::*;

/// `js.name(args)`, or None for a name the module doesn't have.
pub fn call(name: &str, a: &[V]) -> Option<R> {
    let v = |i: usize| a.get(i).cloned().unwrap_or(V::Nil);
    Some(Ok(match name {
        "typeof" => s(type_of(&v(0))),
        "truthy" => V::Bool(truthy(&v(0))),
        "str" => string(to_str(&v(0))),
        // `v.toString()`: an object's own toString when it has one.
        "toString" => {
            let x = v(0);
            let own = match &x {
                V::Rec(r) => r.borrow().iter().find(|(k, f)| &**k == "toString" && matches!(f, V::Fun(_))).map(|(_, f)| f.clone()),
                _ => None,
            };
            return Some(match own {
                Some(f) => crate::value::call(&f, Vec::new()),
                None => Ok(string(to_str(&x))),
            });
        }
        "number" => V::Float(number(&v(0))),
        "add" => add(&v(0), &v(1)),
        "div" => V::Float(number(&v(0)) / number(&v(1))),
        "sub" => V::Float(number(&v(0)) - number(&v(1))),
        "mul" => V::Float(number(&v(0)) * number(&v(1))),
        // `<` and friends: text by UTF-16 units, anything else as numbers (NaN: false).
        "compare" => V::Bool({
            let (x, op, y) = (v(0), to_str(&v(1)), v(2));
            let order = match (&x, &y) {
                (V::Str(p), V::Str(q)) => Some(p.encode_utf16().cmp(q.encode_utf16())),
                _ => number(&x).partial_cmp(&number(&y)),
            };
            match (order, op.as_str()) {
                (None, _) => false,
                (Some(o), "<") => o.is_lt(),
                (Some(o), ">") => o.is_gt(),
                (Some(o), "<=") => o.is_le(),
                (Some(o), ">=") => o.is_ge(),
                _ => return Some(panic(format!("no comparison `{}`", op))),
            }
        }),
        "mod" => V::Float(number(&v(0)) % number(&v(1))),
        "parseFloat" => V::Float(parse_float(&to_str(&v(0)))),
        "isFinite" => V::Bool(number(&v(0)).is_finite()),
        "isNaN" => V::Bool(number(&v(0)).is_nan()),
        "round" => V::Float((number(&v(0)) + 0.5).floor()),
        "exec" => return Some(exec(&to_str(&v(0)), &to_str(&v(1)), &to_str(&v(2)))),
        // A regular expression with `g` or `y` remembers where it got to.
        // `f(a, b)` for a function kept as a value: missing arguments are
        // nil, extra ones left out, as in JavaScript.
        "invoke" => {
            let args = match v(1) {
                V::List(l) => l.to_vec(),
                _ => Vec::new(),
            };
            return Some(match v(0) {
                f @ V::Fun(_) => crate::value::call(&f, args),
                other => thrown(format!("TypeError: {} is not a function", to_str(&other))),
            });
        }
        // A ported `function` that reads `this`: `f(this, ...args)` becomes a
        // function called without one (`this` is undefined), and remembered,
        // so a call on a record or `.call(self, ...)` gives it its `this`.
        "thisFunction" => {
            let f = v(0);
            let inner = f.clone();
            let takes = if let V::Fun(rc) = &f { rc.1.saturating_sub(1) } else { 0 };
            return Some(Ok(V::Fun(std::rc::Rc::new(Fun(
                Box::new(move |args: Vec<V>| {
                    let mut all = vec![V::Nil];
                    all.extend(args);
                    crate::value::call(&inner, all)
                }),
                takes,
                Some(f),
                std::cell::RefCell::new(None),
            )))));
        }
        // `f.call(self, a)`, `f.apply(self, list)`: a this-function gets `self`.
        "callWith" => return Some(call_with(&v(0), &v(1), v(2))),
        // `o.f(a)`, `o[k](a)`: the function under the key, with `o` as its `this`.
        "callField" => {
            let f = match get(&v(0), &v(1)) {
                Ok(f) => f,
                Err(e) => return Some(Err(e)),
            };
            return Some(call_with(&f, &v(0), v(2)));
        }
        // `function () { ... arguments ... }` and `(...rest) => ...`: f takes
        // all it's given as one list.
        "variadic" => {
            let f = v(0);
            let named = number(&v(1)) as usize;
            return Some(Ok(crate::value::fun_of(named, move |args: Vec<V>| crate::value::call(&f, vec![crate::value::list(args)]))));
        }
        // `new C(a)` for a value C: ported functions are called; anything
        // else isn't a constructor, as JavaScript says.
        "construct" => {
            let args = match v(1) {
                V::List(l) => l.to_vec(),
                _ => Vec::new(),
            };
            return Some(match v(0) {
                // A constructor that returns nothing gives a new object, as `new` does.
                f @ V::Fun(_) => match crate::value::call(&f, args) {
                    Ok(V::Rec(r)) => Ok(V::Rec(r)),
                    Ok(made @ (V::List(_) | V::Fun(_))) => Ok(made),
                    Ok(_) => Ok(V::Rec(std::rc::Rc::new(std::cell::RefCell::new(Default::default())))),
                    Err(e) => Err(e),
                },
                other => thrown(format!("TypeError: {} is not a constructor", to_str(&other))),
            });
        }
        // `new Date(...)`, `Date.now()`, `Date.UTC(...)`, `Date.parse(text)`.
        "date" => crate::jsdate::construct(&match v(0) {
            V::List(l) => l.to_vec(),
            _ => Vec::new(),
        }),
        "dateNow" => V::Float(crate::host::now_ms().floor()),
        "dateUTC" => V::Float(crate::jsdate::utc_of(&match v(0) {
            V::List(l) => l.to_vec(),
            _ => Vec::new(),
        })),
        "dateParse" => V::Float(crate::jsdate::parse(&to_str(&v(0)))),
        "regexState" => rec(vec![("lastIndex", V::Float(0.0)), ("index", V::Float(0.0))]),
        "execFrom" => return Some(exec_from(&v(0), &to_str(&v(1)), &to_str(&v(2)), &to_str(&v(3)))),
        // (An object with its own `replace`, as `edit(re).replace(/x/, y)`: that.)
        "replace" if matches!(v(0), V::Rec(_)) && matches!(get(&v(0), &s("replace")), Ok(V::Fun(_))) => {
            let re = regex_value(&to_str(&v(1)), &to_str(&v(2)));
            return Some(method(&v(0), "replace", &[re, v(3)]));
        }
        "replace" => return Some(replace(&to_str(&v(0)), &to_str(&v(1)), &to_str(&v(2)), &to_str(&v(3)))),
        "nullValue" => null(),
        "get" => return Some(get(&v(0), &v(1))),
        "set" => return Some(set(&v(0), &v(1), v(2))),
        "isArray" => V::Bool(matches!(v(0), V::List(_))),
        // `new Array(n)`: n empty places.
        "array" => list(vec![V::Nil; number(&v(0)).max(0.0) as usize]),
        "setLength" => match v(0) {
            V::List(items) => {
                let n = number(&v(1)).max(0.0) as usize;
                items.borrow_mut().resize(n, V::Nil);
                v(1)
            }
            // (Of a record: its own field.)
            V::Rec(_) if !is_null(&v(0)) => return Some(set(&v(0), &s("length"), v(1))),
            other => return Some(panic(format!("can't set the length of {}", type_of(&other)))),
        },
        "keys" => match v(0) {
            V::Rec(r) => list(key_order(r.borrow().iter().map(|(k, _)| k).filter(|k| &***k != "__class")).into_iter().map(|k| s(&k)).collect()),
            V::Obj(o) => list(o.fields.borrow().iter().map(|(k, _)| s(k)).collect()),
            // (A place with nothing in it is a hole, as `[ , 'x']` has.)
            V::List(items) => list(items.borrow().iter().enumerate().filter(|(_, x)| !matches!(x, V::Nil)).map(|(i, _)| string(i.to_string())).collect()),
            V::Str(t) => list((0..t.encode_utf16().count()).map(|i| string(i.to_string())).collect()),
            other if !matches!(other, V::Nil) && !is_null(&other) => list(vec![]),
            other => return Some(panic(format!("Object.keys needs an object, got {}", type_of(&other)))),
        },
        "filter" | "every" | "some" | "forEach" | "find" | "findIndex" => return Some(each(name, &v(0), &v(1))),
        "sort" => return Some(sort(&v(0), &v(1))),
        "push" => match v(0) {
            V::List(items) => {
                a.iter().skip(1).for_each(|x| items.push(x.clone()));
                V::Float(items.len() as f64)
            }
            other => return Some(panic(format!("push needs a list, got {}", type_of(&other)))),
        },
        "indexOf" => V::Float(index_of(&v(0), &v(1), &v(2))),
        "regex" => regex_value(&to_str(&v(0)), &if matches!(v(1), V::Nil) { String::new() } else { to_str(&v(1)).to_string() }),
        // `{...a, b: 1}`: the parts' keys in order (nothing from undefined or null).
        "merge" => {
            let out = rec(vec![]);
            let parts = match v(0) {
                V::List(xs) => xs.to_vec(),
                _ => vec![],
            };
            for p in parts {
                match &p {
                    V::Rec(r) => {
                        if is_null(&p) {
                            continue;
                        }
                        let fields: Vec<(Str, V)> = r.borrow().iter().filter(|(k, _)| &**k != "__class").map(|(k, v)| (k.clone(), v.clone())).collect();
                        for (k, v) in fields {
                            if let Err(e) = set(&out, &V::Str(k), v) {
                                return Some(Err(e));
                            }
                        }
                    }
                    V::Obj(o) => {
                        let fields: Vec<(&'static str, V)> = o.fields.borrow().clone();
                        for (k, v) in fields {
                            if let Err(e) = set(&out, &s(k), v) {
                                return Some(Err(e));
                            }
                        }
                    }
                    V::List(items) => {
                        let items: Vec<V> = items.to_vec();
                        for (i, v) in items.into_iter().enumerate() {
                            if let Err(e) = set(&out, &string(i.to_string()), v) {
                                return Some(Err(e));
                            }
                        }
                    }
                    V::Str(t) => {
                        for (i, c) in t.encode_utf16().collect::<Vec<u16>>().chunks(1).enumerate() {
                            if let Err(e) = set(&out, &string(i.to_string()), string(String::from_utf16_lossy(c))) {
                                return Some(Err(e));
                            }
                        }
                    }
                    _ => {}
                }
            }
            out
        }
        // `key in object`, `object.hasOwnProperty(key)`.
        "hasKey" => {
            let k = to_str(&v(1));
            match v(0) {
                V::Rec(r) => V::Bool(k != "__class" && r.borrow().has(&k)),
                V::Obj(o) => V::Bool(o.fields.borrow().iter().any(|(n, _)| **n == *k)),
                V::Str(t) => V::Bool(k == "length" || k.parse::<usize>().is_ok_and(|i| i.to_string() == k && i < t.encode_utf16().count())),
                V::List(items) => V::Bool(k == "length" || k.parse::<usize>().is_ok_and(|i| i.to_string() == k && items.borrow().get(i).is_some_and(|x| !matches!(x, V::Nil)))),
                other => return Some(thrown(format!("TypeError: Cannot use 'in' operator to search for '{}' in {}", k, to_str(&other)))),
            }
        }
        // `delete o[k]`: the key gone from a record (a list's item left
        // empty, as nil); true, as JavaScript gives for what it can delete.
        "deleteKey" => {
            let k = to_str(&v(1));
            match v(0) {
                V::Rec(r) => r.borrow_mut().retain(|(n, _)| **n != *k),
                V::List(items) => {
                    if let Some(item) = k.parse::<usize>().ok().filter(|i| i.to_string() == k).and_then(|i| items.borrow_mut().get_mut(i).map(|x| std::mem::replace(x, V::Nil))) {
                        drop(item);
                    }
                }
                V::Nil => return Some(thrown(format!("TypeError: Cannot convert undefined or null to object (deleting '{}')", k))),
                _ => {}
            }
            V::Bool(true)
        }
        // What `for ... of` goes through: a list's items, text's characters.
        "collection" => collection(&to_str(&v(0)), &v(1)),
        "fromCharCode" => match v(0) {
            V::List(xs) => {
                let units: Vec<u16> = xs.to_vec().iter().map(|x| { let n = number(x); if n.is_finite() { (n as i64 & 0xFFFF) as u16 } else { 0 } }).collect();
                string(String::from_utf16_lossy(&units))
            }
            _ => string(String::new()),
        },
        // `String.fromCodePoint`: a code point out of range is U+FFFD.
        "fromCodePoint" => match v(0) {
            V::List(xs) => string(
                xs.borrow()
                    .iter()
                    .map(|x| {
                        let n = number(x);
                        if n.is_finite() && n >= 0.0 && n.fract() == 0.0 { char::from_u32(n as u32).unwrap_or('\u{FFFD}') } else { '\u{FFFD}' }
                    })
                    .collect(),
            ),
            _ => string(String::new()),
        },
        // encodeURI (or encodeURIComponent): UTF-8 bytes as %XX, but for the
        // characters it keeps.
        "encodeUri" => {
            let text = to_str(&v(0));
            let component = matches!(v(1), V::Bool(true));
            let mut out = String::new();
            for c in text.chars() {
                let keep = c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) || (!component && ";,/?:@&=+$#".contains(c));
                if keep {
                    out.push(c);
                } else {
                    let mut buf = [0u8; 4];
                    for b in c.encode_utf8(&mut buf).bytes() {
                        out.push_str(&format!("%{:02X}", b));
                    }
                }
            }
            string(out)
        }
        "fillRandom" => {
            let xs = v(0);
            if let V::List(items) = &xs {
                let n = items.len();
                let at = |x: V, d: usize| match x {
                    V::Nil => d,
                    x => { let f = number(&x); if f.is_finite() && f > 0.0 { (f as usize).min(n) } else { 0 } }
                };
                let from = at(v(1), 0);
                let to = at(v(2), n).max(from);
                let bytes = crate::host::secure_bytes(to - from).unwrap_or_else(|_| vec![0; to - from]);
                for (i, b) in bytes.into_iter().enumerate() {
                    items.set(from + i, V::Float(b as f64));
                }
            }
            xs
        }
        // `new TypeError(message)`: an error that keeps its name, and takes
        // fields of its own (`err.code = "E_ARG"`).
        "error" => crate::value::rec(vec![
            ("__class", string(format!("Js{}__", to_str(&v(0))))),
            ("name", v(0)),
            ("message", if matches!(v(1), V::Nil) { string(String::new()) } else { string(to_str(&v(1))) }),
            ("stack", string(String::new())),
        ]),
        "radix" => match (v(0), v(1)) {
            (n @ (V::Int(_) | V::Float(_)), r) if !matches!(r, V::Nil) => {
                let r = number(&r);
                if !(2.0..37.0).contains(&r) {
                    return Some(thrown("RangeError: toString() radix must be between 2 and 36".to_string()));
                }
                if r as u32 == 10 { string(to_str(&n).to_string()) } else { string(radix(number(&n), r as u32)) }
            }
            (x, _) => string(to_str(&x).to_string()),
        },
        "clz32" => {
            let f = number(&v(0));
            let u = if f.is_finite() { (f.trunc() as i64) as u32 } else { 0 };
            V::Float(u.leading_zeros() as f64)
        }
        "typedArray" => match v(0) {
            V::Float(f) if !(f >= 0.0) || f > 4294967295.0 || f != f.trunc() => return Some(throw(exc(format!("Invalid typed array length: {}", to_str(&V::Float(f)))))),
            V::Int(n) if !(0..=4294967295).contains(&n) => return Some(throw(exc(format!("Invalid typed array length: {}", n)))),
            V::Float(f) => list(vec![V::Float(0.0); f as usize]),
            V::Int(n) => list(vec![V::Float(0.0); n as usize]),
            V::List(xs) => list(xs.to_vec().iter().map(|x| V::Float(number(x))).collect()),
            _ => list(vec![]),
        },
        "arrayFrom" => {
            let x = v(0);
            let items: Vec<V> = match &x {
                V::List(xs) => xs.to_vec(),
                V::Str(t) => t.chars().map(|c| string(c.to_string())).collect(),
                c if collection_of(c).is_some() => match call("iterate", std::slice::from_ref(c)) {
                    Some(Ok(V::List(xs))) => xs.to_vec(),
                    _ => vec![],
                },
                V::Rec(_) => {
                    let n = match get(&x, &string("length".into())) {
                        Ok(V::Float(f)) if f.is_finite() && f > 0.0 => f as usize,
                        Ok(V::Int(i)) if i > 0 => i as usize,
                        _ => 0,
                    };
                    (0..n).map(|i| get(&x, &V::Float(i as f64)).unwrap_or(V::Nil)).collect()
                }
                _ => vec![],
            };
            match v(1) {
                V::Nil => list(items),
                f => {
                    let mut out = Vec::new();
                    for (i, item) in items.into_iter().enumerate() {
                        match crate::value::call(&f, vec![item, V::Float(i as f64)]) {
                            Ok(r) => out.push(r),
                            Err(e) => return Some(Err(e)),
                        }
                    }
                    list(out)
                }
            }
        }
        "matchAll" => return Some(match_all(&v(0), &v(1))),
        "iterate" => match v(0) {
            ref m if matches_of(m).is_some() => {
                let (items, at) = matches_of(m).expect("checked");
                let rest: Vec<V> = items.to_vec().iter().skip(at).cloned().collect();
                let _ = set(m, &s("\u{0}at"), V::Float(items.len() as f64));
                list(rest)
            }
            ref c if collection_of(c).is_some() => {
                let (is_set, items) = collection_of(c).expect("checked");
                let items = items.borrow();
                list(if is_set { items.clone() } else { items.chunks(2).map(|p| list(p.to_vec())).collect() })
            }
            V::List(items) => list(items.to_vec()),
            V::Str(t) => list(t.chars().map(|c| string(c.to_string())).collect()),
            other => return Some(thrown(format!("TypeError: {} is not iterable", to_str(&other)))),
        },
        "method" => {
            let args = match v(2) {
                V::List(xs) => xs.to_vec(),
                _ => vec![],
            };
            return Some(method(&v(0), &to_str(&v(1)), &args));
        }
        "lastIndexOf" => V::Float(last_index_of(&v(0), &v(1), &v(2))),
        "extname" => V::Str(extname(&to_str(&v(0))).into()),
        "substr" => {
            let units: Vec<u16> = to_str(&v(0)).encode_utf16().collect();
            let n = units.len() as f64;
            let start = integer(&v(1));
            let start = if start < 0.0 { (n + start).max(0.0) } else { start.min(n) };
            let len = if matches!(v(2), V::Nil) { n } else { integer(&v(2)).max(0.0) };
            let end = (start + len).min(n);
            string(if end <= start { String::new() } else { String::from_utf16_lossy(&units[start as usize..end as usize]) })
        }
        "slice" => {
            let bounds = |n: usize| -> (usize, usize) {
                let n = n as f64;
                let at = |x: &V, d: f64| -> f64 {
                    if matches!(x, V::Nil) {
                        return d;
                    }
                    let i = integer(x);
                    if i < 0.0 { (n + i).max(0.0) } else { i.min(n) }
                };
                let (a, b) = (at(&v(1), 0.0), at(&v(2), n));
                (a as usize, b.max(a) as usize)
            };
            match v(0) {
                V::List(items) => {
                    let items = items.borrow();
                    let (a, b) = bounds(items.len());
                    list(items[a..b].to_vec())
                }
                other => {
                    let units: Vec<u16> = to_str(&other).encode_utf16().collect();
                    let (a, b) = bounds(units.len());
                    string(String::from_utf16_lossy(&units[a..b]))
                }
            }
        }
        // `class B extends A`: B's methods, and its parent's name. A
        // method an object of B doesn't have itself is looked up here.
        "defineClass" => {
            // (Another package's class of that name keeps it.)
            let mut name = to_str(&v(0)).to_string();
            let taken = |n: &str| CLASSES.with(|c| c.borrow().contains_key(n));
            if taken(&name) {
                let n = (2..).find(|n| !taken(&format!("{}#{}", name, n))).unwrap_or(2);
                name = format!("{}#{}", name, n);
            }
            let parent = match v(1) {
                V::Nil => None,
                p => Some(to_str(&p).to_string()),
            };
            CLASSES.with(|c| c.borrow_mut().insert(name.to_string(), (parent, v(2))));
            string(name.to_string())
        }
        // `C.prototype` as a value: C's methods, which what's put there
        // joins (`proto.date = function () {...}`).
        "prototype" => {
            let class = to_str(&v(0)).to_string();
            if let Some(made) = PROTOTYPES.with(|p| p.borrow().get(&class).cloned()) {
                return Some(Ok(made));
            }
            let methods: Vec<(String, V)> = CLASSES.with(|m| match m.borrow().get(&class) {
                Some((_, V::Rec(r))) => r.borrow().iter().filter(|(k, _)| !k.starts_with("__get_") && !k.starts_with("__set_")).map(|(k, f)| (k.to_string(), f.clone())).collect(),
                _ => Vec::new(),
            });
            let made = crate::value::rec(vec![]);
            for (k, f) in methods {
                let taking = match call("thisFunction", &[f]) {
                    Some(Ok(f)) => f,
                    other => return other,
                };
                if let Err(e) = set(&made, &string(k), taking) {
                    return Some(Err(e));
                }
            }
            PROTOTYPES.with(|p| p.borrow_mut().insert(class, made.clone()));
            return Some(Ok(made));
        }
        // `x instanceof A`: x's class is A, or a class that extends it.
        "isA" => {
            let want = to_str(&v(1));
            let mut class = class_name(&v(0));
            let mut found = false;
            while let Some(c) = class {
                if plain_class(&c) == plain_class(&want) {
                    found = true;
                    break;
                }
                class = CLASSES.with(|m| m.borrow().get(&*c).and_then(|(p, _)| p.clone()));
            }
            V::Bool(found)
        }
        "instanceOf" => V::Bool(match v(0) {
            V::Rec(r) => r.borrow().iter().any(|(k, x)| &**k == "__class" && matches!(x, V::Str(t) if plain_class(t) == to_str(&v(1)))),
            _ => false,
        }),
        "bit" => {
            let (x, y) = (int32(&v(0)), int32(&v(2)));
            V::Float(match &*to_str(&v(1)) {
                "|" => (x | y) as f64,
                "&" => (x & y) as f64,
                "^" => (x ^ y) as f64,
                "<<" => x.wrapping_shl(y as u32 & 31) as f64,
                ">>" => x.wrapping_shr(y as u32 & 31) as f64,
                ">>>" => ((x as u32) >> (y as u32 & 31)) as f64,
                other => return Some(panic(format!("no bit operator `{}`", other))),
            })
        }
        "nullish" => V::Bool(empty(&v(0))),
        "toFixed" => string(to_fixed(number(&v(0)), number(&v(1)))),
        // Text is UTF-16 code units in JavaScript.
        "charCodeAt" => {
            let units = utf16(&v(0));
            let i = number(&v(1));
            let i = if i.is_nan() { 0.0 } else { i.trunc() };
            V::Float(if i < 0.0 || i >= units.len() as f64 { f64::NAN } else { units[i as usize] as f64 })
        }
        "substring" => {
            let units = utf16(&v(0));
            let clamp = |x: &V, default: usize| -> usize {
                if matches!(x, V::Nil) {
                    return default;
                }
                let n = number(x);
                if n.is_nan() { 0 } else { n.trunc().clamp(0.0, units.len() as f64) as usize }
            };
            let (a, b) = (clamp(&v(1), 0), clamp(&v(2), units.len()));
            let (a, b) = if a > b { (b, a) } else { (a, b) };
            string(String::from_utf16_lossy(&units[a..b]))
        }
        "search" => {
            let text = to_str(&v(0));
            let r = match regex(&to_str(&v(1)), &to_str(&v(2))) {
                Ok(r) => r,
                Err(e) => return Some(Err(e)),
            };
            V::Float(match r.find(&text) {
                Ok(Some(m)) => text[..m.start()].encode_utf16().count() as f64,
                Ok(None) => -1.0,
                Err(e) => return Some(panic(format!("the regular expression failed: {}", e))),
            })
        }
        "parseInt" => V::Float(parse_int(&to_str(&v(0)), &v(1))),
        "numberIsNaN" => V::Bool(matches!(v(0), V::Float(x) if x.is_nan())),
        "numberIsInteger" => V::Bool(matches!(v(0), V::Int(_)) || matches!(v(0), V::Float(x) if x.is_finite() && x == x.trunc())),
        "trunc" => V::Float(number(&v(0)).trunc()),
        "floor" => V::Float(number(&v(0)).floor()),
        "ceil" => V::Float(number(&v(0)).ceil()),
        "sign" => {
            let n = number(&v(0));
            V::Float(if n.is_nan() || n == 0.0 { n } else { n.signum() })
        }
        // `a === b`, and `a == b`, of values that may be anything.
        // A function with fields of its own: a class with its statics.
        "withFields" => {
            if let V::Rec(r) = v(1) {
                let all: Vec<(String, V)> = r.borrow().iter().map(|(k, x)| (k.to_string(), x.clone())).collect();
                for (k, x) in all {
                    if let Err(e) = set(&v(0), &string(k), x) {
                        return Some(Err(e));
                    }
                }
            }
            v(0)
        }
        "same" => V::Bool(same(&v(0), &v(1))),
        "like" => V::Bool(like(&v(0), &v(1))),
        "typeTag" => {
            let t = match v(0) {
                ref d if crate::jsdate::time_of(d).is_some() => "Date",
                V::Nil => "Null",
                V::Bool(_) => "Boolean",
                V::Int(_) | V::Float(_) => "Number",
                V::Str(_) => "String",
                V::List(_) => "Array",
                V::Fun(_) => "Function",
                ref r @ V::Rec(_) if regex_parts(r).is_some() => "RegExp",
                ref r @ V::Rec(_) if collection_of(r).is_some() => {
                    if collection_of(r).is_some_and(|(set, _)| set) { "Set" } else { "Map" }
                }
                _ => "Object",
            };
            string(format!("[object {}]", t))
        }
        "reduce" => return Some(reduce(&v(0), &v(1), &v(2), truthy(&v(3)))),
        // `v instanceof Array` and JavaScript's other own classes.
        "builtInstanceOf" => {
            let x = v(0);
            if matches!(x, V::Nil) || is_null(&x) {
                return Some(Ok(V::Bool(false)));
            }
            let name = to_str(&v(1));
            V::Bool(match &*name {
                "Array" => matches!(x, V::List(_)),
                "Object" => !matches!(x, V::Bool(_) | V::Int(_) | V::Float(_) | V::Str(_)),
                "Function" => matches!(x, V::Fun(_)),
                // (A record of a class that extends Error, in a ported package: `JsError__`.)
                _ if ERRORS.contains(&&*name) && matches!(x, V::Rec(_)) => extends(&x, &format!("Js{}__", name)),
                "Error" => matches!(x, V::Exc(_)),
                _ if ERRORS.contains(&&*name) => matches!(&x, V::Exc(e) if e.message.starts_with(&format!("{}:", name))),
                "RegExp" => regex_parts(&x).is_some(),
                "Date" => crate::jsdate::time_of(&x).is_some(),
                "Map" => collection_of(&x).is_some_and(|(set, _)| !set),
                "Set" => collection_of(&x).is_some_and(|(set, _)| set),
                _ => false,
            })
        }
        // Whether o has a function of its own under the key.
        "ownFunction" => {
            let key = to_str(&v(1));
            V::Bool(match v(0) {
                V::Rec(r) => r.borrow().iter().any(|(k, x)| **k == *key && matches!(x, V::Fun(_))),
                _ => false,
            })
        }
        // `Object.assign(target, a, b)`: their own fields onto target.
        "assign" => {
            let target = v(0);
            if let V::List(sources) = v(1) {
                for src in sources.borrow().iter() {
                    match src {
                        V::Rec(r) if !is_null(src) => {
                            let fields: Vec<(String, V)> = r.borrow().iter().filter(|(k, _)| &**k != "__class").map(|(k, x)| (k.to_string(), x.clone())).collect();
                            for (k, x) in fields {
                                if let Err(e) = set(&target, &string(k), x) {
                                    return Some(Err(e));
                                }
                            }
                        }
                        V::List(items) => {
                            let items: Vec<V> = items.to_vec();
                            for (i, x) in items.into_iter().enumerate() {
                                if let Err(e) = set(&target, &string(i.to_string()), x) {
                                    return Some(Err(e));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            target
        }
        "numberIsFinite" => V::Bool(matches!(v(0), V::Int(_)) || matches!(v(0), V::Float(x) if x.is_finite())),
        "join" => match v(0) {
            V::List(items) => {
                let sep = if matches!(v(1), V::Nil) { ",".to_string() } else { to_str(&v(1)) };
                string(items.to_vec().iter().map(|x| if empty(x) { String::new() } else { to_str(x) }).collect::<Vec<_>>().join(&sep))
            }
            other => return Some(panic(format!("join needs a list, got {}", type_of(&other)))),
        },
        "split" => {
            let (text, sep) = (to_str(&v(0)), to_str(&v(1)));
            if sep.is_empty() {
                list(text.chars().map(|c| string(c.to_string())).collect())
            } else {
                list(text.split(sep.as_str()).map(s).collect())
            }
        }
        "map" => {
            let V::List(items) = v(0) else { return Some(panic(format!("map needs a list, got {}", type_of(&v(0))))) };
            let items: Vec<V> = items.to_vec();
            let mut out = Vec::with_capacity(items.len());
            for (i, x) in items.iter().enumerate() {
                match crate::value::call(&v(1), vec![x.clone(), V::Int(i as i64), v(0)]) {
                    Ok(r) => out.push(r),
                    Err(e) => return Some(Err(e)),
                }
            }
            list(out)
        }
        _ => return None,
    }))
}

/// `typeof v`.
/// JavaScript's `null`: the record `{"__js": "null"}` (nil is `undefined`).
pub fn null() -> V {
    crate::value::rec(vec![("__js", s("null"))])
}

pub fn is_null(v: &V) -> bool {
    match v {
        V::Rec(r) => {
            let r = r.borrow();
            r.len() == 1 && &*r[0].0 == "__js" && matches!(&r[0].1, V::Str(t) if &**t == "null")
        }
        _ => false,
    }
}

/// `undefined` or `null`, as `x == null` asks.
fn empty(v: &V) -> bool {
    matches!(v, V::Nil) || is_null(v)
}

pub fn type_of(v: &V) -> &'static str {
    match v {
        V::Nil => "undefined",
        V::Bool(_) => "boolean",
        V::Int(_) | V::Float(_) => "number",
        V::Str(_) => "string",
        V::Fun(_) => "function",
        V::Uniq(_) => "symbol",
        _ => "object",
    }
}

/// Is `v` true in an `if` (JavaScript's rule)?
pub fn truthy(v: &V) -> bool {
    if is_null(v) {
        return false;
    }
    match v {
        V::Nil => false,
        V::Bool(b) => *b,
        V::Int(n) => *n != 0,
        V::Float(x) => *x != 0.0 && !x.is_nan(),
        V::Str(t) => !t.is_empty(),
        _ => true,
    }
}

/// `Number(v)`.
/// What an object's own methods of these names, or its class's, make of it:
/// the first that gives a plain value.
fn own_primitive(v: &V, names: &[&str]) -> Option<V> {
    let V::Rec(r) = v else { return None };
    if is_null(v) {
        return None;
    }
    for name in names {
        let own = r.borrow().get(name).cloned();
        let made = match own {
            Some(f @ V::Fun(_)) => call_with(&f, v, list(vec![])),
            Some(_) => continue,
            None => match class_method(v, name) {
                Some(f) => crate::value::call(&f, vec![v.clone()]),
                None => continue,
            },
        };
        match made {
            Ok(x) if !matches!(x, V::Rec(_) | V::List(_) | V::Obj(_) | V::Set(_)) => return Some(x),
            _ => {}
        }
    }
    None
}

pub fn number(v: &V) -> f64 {
    if is_null(v) {
        return 0.0;
    }
    if let Some(t) = crate::jsdate::time_of(v) {
        return t;
    }
    match v {
        V::Int(n) => *n as f64,
        V::Float(x) => *x,
        V::Bool(b) => *b as i64 as f64,
        V::Nil => f64::NAN,
        V::Str(t) => {
            let t = t.trim();
            match t {
                "" => 0.0,
                "Infinity" | "+Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                // `0xff`, `0o17`, `0b101` (no sign, as JavaScript reads them).
                _ if t.len() > 2 && !t.contains('+') && matches!(t.get(..2), Some("0x" | "0X" | "0o" | "0O" | "0b" | "0B")) => {
                    let radix = match &t[1..2] { "x" | "X" => 16, "o" | "O" => 8, _ => 2 };
                    u128::from_str_radix(&t[2..], radix).map(|n| n as f64).unwrap_or(f64::NAN)
                }
                // Rust also reads `inf` and `nan`, which JavaScript doesn't.
                _ if t.contains(|c: char| c.is_alphabetic() && c != 'e' && c != 'E') => f64::NAN,
                _ => t.parse().unwrap_or(f64::NAN),
            }
        }
        // (An object's own `valueOf`, or its class's: `a < b` of two dates.)
        V::Rec(_) => match own_primitive(v, &["valueOf"]) {
            Some(x) => number(&x),
            None => f64::NAN,
        },
        V::List(items) => {
            let items = items.borrow();
            match items.len() {
                0 => 0.0,
                1 => number(&V::Str(to_str(&items[0]).into())),
                _ => f64::NAN,
            }
        }
        _ => f64::NAN,
    }
}

/// A number as JavaScript writes it: `100`, `1.5`, `1e+21`, `NaN`.
pub fn show_number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x == 0.0 {
        return "0".into();
    }
    let a = x.abs();
    if a >= 1e21 || a < 1e-6 {
        // Rust writes `1e21` and `1.5e-7`; JavaScript `1e+21` and `1.5e-7`.
        let t = format!("{:e}", x);
        return match t.split_once('e') {
            Some((m, e)) if !e.starts_with('-') => format!("{}e+{}", m, e),
            _ => t,
        };
    }
    format!("{}", x)
}

/// `String(v)`.
pub fn to_str(v: &V) -> String {
    if is_null(v) {
        return "null".into();
    }
    if let Some(text) = crate::jsdate::as_text(v) {
        return text;
    }
    match v {
        V::Nil => "undefined".into(),
        V::Bool(b) => b.to_string(),
        V::Int(n) => n.to_string(),
        V::Float(x) => show_number(*x),
        V::Str(t) => t.to_string(),
        V::List(items) => items
            .borrow()
            .iter()
            .map(|x| if empty(x) { String::new() } else { to_str(x) })
            .collect::<Vec<_>>()
            .join(","),
        V::Rec(_) if extends(v, "JsError__") => error_text(&error_field(v, "name"), &error_field(v, "message")),
        V::Rec(_) => match own_primitive(v, &["toString", "valueOf"]) {
            Some(x) => to_str(&x),
            None => "[object Object]".into(),
        },
        V::Obj(_) => "[object Object]".into(),
        V::Exc(e) => {
            let (name, message) = exception_parts(&e.message);
            error_text(name, message)
        }
        other => show(other),
    }
}

/// `a + b`: text if either side is text (or a list or object), else a number.
pub fn add(a: &V, b: &V) -> V {
    // (An object with a `valueOf` of its own or its class's: what that gives.)
    for (x, other, first) in [(a, b, true), (b, a, false)] {
        if matches!(x, V::Rec(_)) {
            if let Some(p) = own_primitive(x, &["valueOf", "toString"]) {
                return if first { add(&p, other) } else { add(other, &p) };
            }
        }
    }
    let texty = |v: &V| matches!(v, V::Str(_) | V::List(_) | V::Rec(_) | V::Obj(_)) && !is_null(v);
    if texty(a) || texty(b) {
        return string(to_str(a) + &to_str(b));
    }
    if let (V::Int(x), V::Int(y)) = (a, b) {
        if let Some(n) = x.checked_add(*y) {
            return V::Int(n);
        }
    }
    V::Float(number(a) + number(b))
}

/// `parseFloat(text)`: the longest number at the start, or NaN.
pub fn parse_float(t: &str) -> f64 {
    let t = t.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if t[i..].starts_with("Infinity") {
        return if b.first() == Some(&b'-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > start
    };
    let mut any = digits(&mut i);
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        if digits(&mut j) || any {
            any = true;
            i = j;
        }
    }
    if !any {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if digits(&mut j) {
            i = j;
        }
    }
    t[..i].parse().unwrap_or(f64::NAN)
}

thread_local! {
    static REGEXES: std::cell::RefCell<std::collections::HashMap<(String, String), std::rc::Rc<fancy_regex::Regex>>> = Default::default();
}

thread_local! {
    /// The classes ported code defined: each one's parent and methods.
    static PROTOTYPES: std::cell::RefCell<std::collections::HashMap<String, V>> = Default::default();
    static CLASSES: std::cell::RefCell<std::collections::HashMap<String, (Option<String>, V)>> = Default::default();
}

/// The class of an object of a ported class (its `__class`).
fn plain_class(name: &str) -> &str {
    name.split('#').next().unwrap_or(name)
}

fn class_name(v: &V) -> Option<String> {
    let V::Rec(r) = v else { return None };
    r.borrow().iter().find(|(k, _)| &**k == "__class").and_then(|(_, c)| match c {
        V::Str(s) => Some(s.to_string()),
        _ => None,
    })
}

/// The method `name` of an object's class or the classes it extends: what
/// JavaScript finds on the prototype chain.
pub(crate) fn class_method(v: &V, name: &str) -> Option<V> {
    let mut class = class_name(v)?;
    loop {
        let (parent, found) = CLASSES.with(|m| {
            let m = m.borrow();
            let (parent, methods) = m.get(&class)?;
            let found = match methods {
                V::Rec(r) => r.borrow().iter().find(|(k, _)| &**k == name).map(|(_, f)| f.clone()),
                _ => None,
            };
            Some((parent.clone(), found))
        })?;
        // (Its prototype, where a program has one: what's put there counts.)
        let put = PROTOTYPES.with(|p| p.borrow().get(&class).and_then(|p| if let V::Rec(r) = p { r.borrow().get(name).cloned() } else { None }));
        if let Some(V::Fun(f)) = &put {
            return Some(match &f.2 {
                Some(inner) => inner.clone(),
                None => {
                    let f = V::Fun(f.clone());
                    crate::value::fun(move |args: Vec<V>| crate::value::call(&f, args[1.min(args.len())..].to_vec()))
                }
            });
        }
        if let Some(f) = found {
            return Some(f);
        }
        class = parent?;
    }
}

/// JavaScript's `TypeError` and `RangeError`: exceptions, which `catch`
/// catches, as JavaScript's code does (a `catch` around `new C()` that
/// isn't a constructor). The message is the same as on the other targets.
pub fn thrown<T>(message: impl Into<String>) -> Result<T, Ctl> {
    Err(Ctl::Thrown(V::Exc(std::rc::Rc::new(crate::value::Exc { message: message.into(), stack: String::new() }))))
}

/// Greek letters with marks: each, its plain capital, and its marks (1 an
/// accent, 2 a dialytika, 4 an iota below).
const GREEK: &str = "ΆΑ1ΈΕ1ΉΗ1ΊΙ1ΌΟ1ΎΥ1ΏΩ1ΐΙ3ΪΙ2ΫΥ2άΑ1έΕ1ήΗ1ίΙ1ΰΥ3ϊΙ2ϋΥ2όΟ1ύΥ1ώΩ1ϓϒ1ϔϒ2ἀΑ0ἁΑ0ἂΑ1ἃΑ1ἄΑ1ἅΑ1ἆΑ1ἇΑ1ἈΑ0ἉΑ0ἊΑ1ἋΑ1ἌΑ1ἍΑ1ἎΑ1ἏΑ1ἐΕ0ἑΕ0ἒΕ1ἓΕ1ἔΕ1ἕΕ1ἘΕ0ἙΕ0ἚΕ1ἛΕ1ἜΕ1ἝΕ1ἠΗ0ἡΗ0ἢΗ1ἣΗ1ἤΗ1ἥΗ1ἦΗ1ἧΗ1ἨΗ0ἩΗ0ἪΗ1ἫΗ1ἬΗ1ἭΗ1ἮΗ1ἯΗ1ἰΙ0ἱΙ0ἲΙ1ἳΙ1ἴΙ1ἵΙ1ἶΙ1ἷΙ1ἸΙ0ἹΙ0ἺΙ1ἻΙ1ἼΙ1ἽΙ1ἾΙ1ἿΙ1ὀΟ0ὁΟ0ὂΟ1ὃΟ1ὄΟ1ὅΟ1ὈΟ0ὉΟ0ὊΟ1ὋΟ1ὌΟ1ὍΟ1ὐΥ0ὑΥ0ὒΥ1ὓΥ1ὔΥ1ὕΥ1ὖΥ1ὗΥ1ὙΥ0ὛΥ1ὝΥ1ὟΥ1ὠΩ0ὡΩ0ὢΩ1ὣΩ1ὤΩ1ὥΩ1ὦΩ1ὧΩ1ὨΩ0ὩΩ0ὪΩ1ὫΩ1ὬΩ1ὭΩ1ὮΩ1ὯΩ1ὰΑ1άΑ1ὲΕ1έΕ1ὴΗ1ήΗ1ὶΙ1ίΙ1ὸΟ1όΟ1ὺΥ1ύΥ1ὼΩ1ώΩ1ᾀΑ4ᾁΑ4ᾂΑ5ᾃΑ5ᾄΑ5ᾅΑ5ᾆΑ5ᾇΑ5ᾈΑ4ᾉΑ4ᾊΑ5ᾋΑ5ᾌΑ5ᾍΑ5ᾎΑ5ᾏΑ5ᾐΗ4ᾑΗ4ᾒΗ5ᾓΗ5ᾔΗ5ᾕΗ5ᾖΗ5ᾗΗ5ᾘΗ4ᾙΗ4ᾚΗ5ᾛΗ5ᾜΗ5ᾝΗ5ᾞΗ5ᾟΗ5ᾠΩ4ᾡΩ4ᾢΩ5ᾣΩ5ᾤΩ5ᾥΩ5ᾦΩ5ᾧΩ5ᾨΩ4ᾩΩ4ᾪΩ5ᾫΩ5ᾬΩ5ᾭΩ5ᾮΩ5ᾯΩ5ᾰΑ0ᾱΑ0ᾲΑ5ᾳΑ4ᾴΑ5ᾶΑ1ᾷΑ5ᾸΑ0ᾹΑ0ᾺΑ1ΆΑ1ᾼΑ4ῂΗ5ῃΗ4ῄΗ5ῆΗ1ῇΗ5ῈΕ1ΈΕ1ῊΗ1ΉΗ1ῌΗ4ῐΙ0ῑΙ0ῒΙ3ΐΙ3ῖΙ1ῗΙ3ῘΙ0ῙΙ0ῚΙ1ΊΙ1ῠΥ0ῡΥ0ῢΥ3ΰΥ3ῤΡ0ῥΡ0ῦΥ1ῧΥ3ῨΥ0ῩΥ0ῪΥ1ΎΥ1ῬΡ0ῲΩ5ῳΩ4ῴΩ5ῶΩ1ῷΩ5ῸΟ1ΌΟ1ῺΩ1ΏΩ1ῼΩ4ΩΩ0";

/// Text in Greek capitals, which carry no accents (άνθρωπος is ΑΝΘΡΩΠΟΣ). A
/// dialytika stays, and is added where an accent was what kept two vowels
/// apart (μάιος is ΜΑΪΟΣ); ή alone, "or", keeps its accent.
fn greek_upper(text: &str) -> String {
    let marked: std::collections::HashMap<char, (char, u32)> = {
        let all: Vec<char> = GREEK.chars().collect();
        all.chunks(3).map(|c| (c[0], (c[1], c[2].to_digit(10).unwrap_or(0)))).collect()
    };
    let chars: Vec<char> = text.chars().collect();
    let cased = |c: char| c.is_lowercase() || c.is_uppercase();
    let mark = |c: char| matches!(c, '\u{300}'..='\u{36f}');
    let mut out = String::with_capacity(text.len());
    let (mut i, mut apart) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        let plain = c.to_uppercase().next().unwrap_or(c);
        let Some(&(base, mut marks)) = marked.get(&c).or(matches!(plain, 'Α'..='Ω').then_some(&(plain, 0))) else {
            out.extend(c.to_uppercase());
            apart = false;
            i += 1;
            continue;
        };
        let split = apart && matches!(base, 'Ι' | 'Υ') && marks & 2 == 0;
        let (start, composed) = (i, marks & 2 != 0 || split);
        let (mut after, mut below) = (false, marks / 4);
        i += 1;
        while let Some(m) = chars.get(i) {
            marks |= match m {
                '\u{300}' | '\u{301}' | '\u{342}' | '\u{302}' | '\u{303}' | '\u{311}' => 1,
                '\u{308}' => 2,
                '\u{344}' => 3,
                '\u{345}' => {
                    below += 1;
                    0
                }
                '\u{304}' | '\u{306}' | '\u{313}' | '\u{314}' | '\u{343}' => 0,
                _ => break,
            };
            after = true;
            i += 1;
        }
        let vowel = "ΑΕΗΙΟΥΩ".contains(base);
        let alone = base == 'Η' && marks == 1 && below == 0 && !(start > 0 && chars[..start].iter().rev().find(|c| !mark(**c)).is_some_and(|c| cased(*c))) && !chars[i..].iter().find(|c| !mark(**c)).is_some_and(|c| cased(*c));
        match (base, alone, marks & 2 != 0 || split) {
            (_, true, _) if after => out.push_str("Η\u{301}"),
            (_, true, _) => out.push('Ή'),
            ('Ι', _, true) if composed => out.push('Ϊ'),
            ('Υ', _, true) if composed => out.push('Ϋ'),
            (_, _, true) => out.extend([base, '\u{308}']),
            _ => out.push(base),
        }
        (0..below).for_each(|_| out.push('Ι'));
        apart = vowel && marks & 1 != 0 && !composed;
    }
    out
}

/// JavaScript's `[^]` (any character) as `[\s\S]`, and `[]` (none) as `(?!)`,
/// which Rust's regular expressions write that way.
fn js_classes(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                // `\cJ`: a control character. `\0`: the character 0.
                Some('c') if chars.peek().is_some_and(|l| l.is_ascii_alphabetic()) => {
                    let l = chars.next().unwrap_or('@');
                    out.push_str(&format!("\\x{:02X}", l as u32 % 32));
                }
                Some('0') if !chars.peek().is_some_and(|d| d.is_ascii_digit()) => out.push_str("\\x00"),
                // What means something after a `\` in Rust's and only itself
                // in JavaScript's (`\<`, `\a`, `\h`).
                Some(n @ ('<' | '>' | 'a' | 'e' | 'g' | 'h' | 'i' | 'j' | 'l' | 'm' | 'o' | 'q' | 'y' | 'z' | 'A' | 'C' | 'E' | 'F' | 'G' | 'H' | 'I' | 'J' | 'K' | 'L' | 'M' | 'N' | 'O' | 'Q' | 'R' | 'T' | 'U' | 'V' | 'X' | 'Y' | 'Z' | '_')) => out.push(n),
                Some(n) => out.extend(['\\', n]),
                None => out.push(c),
            },
            '[' if !in_class => {
                let rest: String = chars.clone().take(2).collect();
                if rest.starts_with("^]") {
                    chars.next();
                    chars.next();
                    out.push_str("[\\s\\S]");
                } else if rest.starts_with(']') {
                    chars.next();
                    out.push_str("(?!)");
                } else {
                    in_class = true;
                    out.push(c);
                }
            }
            ']' if in_class => {
                in_class = false;
                out.push(c);
            }
            // `a{,2}`: a brace with no number after it is itself.
            '{' if !in_class && !chars.peek().is_some_and(|d| d.is_ascii_digit()) && !["\\p", "\\P", "\\u", "\\x"].iter().any(|e| out.ends_with(e)) => out.push_str("\\{"),
            // `[.*+?^${}()|[\]\\]`: a `[` in a class is itself in JavaScript,
            // and `&&` and `~~` are too (in Rust's they're set operations).
            '[' => out.push_str("\\["),
            '&' | '~' if in_class && chars.peek() == Some(&c) => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// JavaScript's text is UTF-16, and a pattern can name the halves of a
/// character past U+FFFF (`[\ud800-\udbff][\udc00-\udfff]`, an emoji). Here
/// such a character is one: the halves together are it, and a half alone is
/// in no text.
fn whole_characters(pattern: &str) -> std::borrow::Cow<'_, str> {
    thread_local! {
        static HALVES: [regex::Regex; 5] = {
            const HIGH: &str = r"\\u([dD][89abAB][0-9a-fA-F]{2})";
            const LOW: &str = r"\\u([dD][c-fC-F][0-9a-fA-F]{2})";
            [
                format!(r"\[{HIGH}-{HIGH}\]\[{LOW}-{LOW}\]"),
                format!(r"{HIGH}\[{LOW}-{LOW}\]"),
                format!("{HIGH}{LOW}"),
                r"\[\\u[dD][89abAB][0-9a-fA-F]{2}-\\u[dD][89a-fA-F][0-9a-fA-F]{2}\]|\[\\u[dD][c-fC-F][0-9a-fA-F]{2}-\\u[dD][c-fC-F][0-9a-fA-F]{2}\]".to_string(),
                r"\\u[dD]800-\\u[dD][fF]{3}".to_string(),
            ]
            .map(|p| regex::Regex::new(&p).expect("a pattern of our own"))
        };
    }
    if !pattern.contains("\\ud") && !pattern.contains("\\uD") {
        return pattern.into();
    }
    let unit = |c: &regex::Captures<'_>, i: usize| u32::from_str_radix(&c[i], 16).unwrap_or(0);
    let of = |high: u32, low: u32| 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
    HALVES.with(|[pairs, lows, one, alone, all]| {
        let p = pairs.replace_all(pattern, |c: &regex::Captures<'_>| format!("[\\x{{{:X}}}-\\x{{{:X}}}]", of(unit(c, 1), unit(c, 3)), of(unit(c, 2), unit(c, 4))));
        let p = lows.replace_all(&p, |c: &regex::Captures<'_>| format!("[\\x{{{:X}}}-\\x{{{:X}}}]", of(unit(c, 1), unit(c, 2)), of(unit(c, 1), unit(c, 3))));
        let p = one.replace_all(&p, |c: &regex::Captures<'_>| format!("\\x{{{:X}}}", of(unit(c, 1), unit(c, 2))));
        let p = alone.replace_all(&p, "(?!)");
        // (`[^a\ud800-\udfff]`: nothing past U+FFFF either.)
        halves_left(&all.replace_all(&p, "\\x{10000}-\\x{10FFFF}")).into()
    })
}

/// The halves left in a pattern, which no text has: out of the classes they're
/// in (`[^\ud800-\udbff]` is any character), and nothing by themselves.
fn halves_left(p: &str) -> String {
    let c: Vec<char> = p.chars().collect();
    let half = |i: usize| -> bool {
        c.get(i) == Some(&'\\') && c.get(i + 1) == Some(&'u') && matches!(c.get(i + 2), Some('d' | 'D')) && c.get(i + 3).is_some_and(|x| matches!(x, '8' | '9' | 'a'..='f' | 'A'..='F')) && (4..6).all(|k| c.get(i + k).is_some_and(|x| x.is_ascii_hexdigit()))
    };
    let (mut out, mut i, mut class) = (String::new(), 0, None);
    while i < c.len() {
        match c[i] {
            _ if half(i) => {
                let to = c.get(i + 6) == Some(&'-') && c.get(i + 7).is_some_and(|x| *x != ']');
                match (class.is_some(), to) {
                    (true, true) if half(i + 7) => i += 13,
                    // (`\ud800-\uffff`: what comes after the halves.)
                    (true, true) => {
                        out.push_str("\\x{10000}-\\x{10FFFF}\\uE000");
                        i += 6;
                    }
                    (true, false) => i += 6,
                    (false, _) => {
                        out.push_str("(?!)");
                        i += 6;
                    }
                }
                continue;
            }
            // (`\u0100-\udfff`: up to the halves.)
            '-' if class.is_some() && half(i + 1) => {
                out.push_str("-\\uD7FF\\x{10000}-\\x{10FFFF}");
                i += 7;
                continue;
            }
            '\\' => {
                out.push('\\');
                i += 1;
                out.extend(c.get(i));
            }
            '[' if class.is_none() => {
                class = Some(out.len());
                out.push('[');
            }
            ']' if class.is_some() => {
                let at = class.take().unwrap_or(0);
                match &out[at..] {
                    "[" => out.replace_range(at.., "(?!)"),
                    "[^" => out.replace_range(at.., "[\\s\\S]"),
                    _ => out.push(']'),
                }
            }
            x => out.push(x),
        }
        i += 1;
    }
    out
}

/// A JavaScript regular expression (lookaround included), compiled once.
fn regex(pattern: &str, flags: &str) -> Result<std::rc::Rc<fancy_regex::Regex>, Ctl> {
    let key = (pattern.to_string(), flags.to_string());
    if let Some(r) = REGEXES.with(|m| m.borrow().get(&key).cloned()) {
        return Ok(r);
    }
    let inline: String = ['i', 'm', 's'].into_iter().filter(|f| flags.contains(*f)).collect();
    // JavaScript reads a look-behind from its end: in `(?<=(a)?\p{Mark}*)`
    // the marks are taken first, and the group gets what's before them.
    // Half a character (`\p{Surrogate}`) is never in text here.
    let pattern = &pattern.replace("[\\p{Surrogate}]", "(?!)").replace("[\\p{Cs}]", "(?!)");
    let pattern = &pattern.replace("\\p{Surrogate}", "(?!)").replace("\\p{Cs}", "(?!)");
    let pattern = &js_classes(&whole_characters(pattern)).replace(")?\\p{Mark}*)", ")?(?<!\\p{Mark})\\p{Mark}*)").replace(")?\\p{M}*)", ")?(?<!\\p{M})\\p{M}*)");
    let full = if inline.is_empty() { pattern.to_string() } else { format!("(?{}){}", inline, pattern) };
    // JavaScript has no size limit; patterns with long counted repeats
    // (semver's `\d{0,256}`) need more room than the default 10 MB.
    match fancy_regex::RegexBuilder::new(&full).delegate_size_limit(256 << 20).delegate_dfa_size_limit(64 << 20).build() {
        Ok(r) => {
            let r = std::rc::Rc::new(r);
            REGEXES.with(|m| m.borrow_mut().insert(key, r.clone()));
            Ok(r)
        }
        Err(e) => panic(format!("this regular expression isn't supported: /{}/{} ({})", pattern, flags, e)),
    }
}

/// A number as an integer, JavaScript's way (NaN is 0).
fn integer(v: &V) -> f64 {
    let n = number(v);
    if n.is_nan() { 0.0 } else { n.trunc() }
}

/// JavaScript's ToInt32, for bit operators.
fn int32(v: &V) -> i32 {
    let n = number(v);
    if !n.is_finite() {
        return 0;
    }
    (n.trunc().rem_euclid(4294967296.0) as u64 as u32) as i32
}

/// A list index from a key (`"2"` too), if it is one.
fn index(key: &V) -> Option<usize> {
    let n = match key {
        V::Int(i) => *i as f64,
        V::Float(x) => *x,
        V::Str(t) => t.parse::<f64>().ok().filter(|_| !t.is_empty())?,
        _ => return None,
    };
    (n >= 0.0 && n.fract() == 0.0 && n < 4294967295.0).then_some(n as usize)
}

/// `obj[key]`: nil where JavaScript has `undefined`.
/// A locale (or the first of a list) whose dotted and dotless i differ: Turkish, Azerbaijani.
fn turkic(locale: &V) -> bool {
    matches!(language(locale).as_str(), "tr" | "az")
}

/// The language of a locale, or of the first of a list: `el` of `el-GR`.
fn language(locale: &V) -> String {
    let first = match locale {
        V::List(items) => items.get(0).unwrap_or(V::Nil),
        other => other.clone(),
    };
    if matches!(first, V::Nil) {
        return String::new();
    }
    to_str(&first).to_lowercase().split(['-', '_']).next().unwrap_or("").to_string()
}

thread_local! {
    /// The last text read by position, as UTF-16: a port's loop over a long
    /// text (`s.charCodeAt(i)` for each i) reads the same text again and
    /// again. The text itself is kept, so its memory can't be reused.
    static UTF16: std::cell::RefCell<Option<(std::rc::Rc<str>, std::rc::Rc<Vec<u16>>)>> = const { std::cell::RefCell::new(None) };
}

/// A value's text as UTF-16 code units (JavaScript's positions).
fn utf16(v: &V) -> std::rc::Rc<Vec<u16>> {
    let V::Str(t) = v else {
        return std::rc::Rc::new(to_str(v).encode_utf16().collect());
    };
    // A short text (a character read from the long one) is quick to
    // convert, and mustn't push the long one out.
    if t.len() < 64 {
        return std::rc::Rc::new(t.encode_utf16().collect());
    }
    UTF16.with(|c| {
        if let Some((s, units)) = &*c.borrow() {
            if std::rc::Rc::ptr_eq(s, t) {
                return units.clone();
            }
        }
        let units = std::rc::Rc::new(t.encode_utf16().collect::<Vec<u16>>());
        *c.borrow_mut() = Some((t.clone(), units.clone()));
        units
    })
}

/// `f` called with `self` as its `this` (when it reads one) and `args`.
fn call_with(f: &V, this: &V, args: V) -> R {
    let args = match args {
        V::List(l) => l.to_vec(),
        _ => Vec::new(),
    };
    let V::Fun(rc) = f else {
        return thrown(format!("TypeError: {} is not a function", to_str(f)));
    };
    match &rc.2 {
        Some(inner) => {
            let mut all = vec![this.clone()];
            all.extend(args);
            crate::value::call(inner, all)
        }
        None => crate::value::call(f, args),
    }
}

/// The methods of a list and of a text that can be read as values.
const LIST_METHODS: &str = "at concat entries every fill filter find findIndex flat flatMap forEach includes indexOf join keys lastIndexOf map pop push reduce reduceRight reverse shift slice some sort splice toString unshift values";
const TEXT_METHODS: &str = "at charAt charCodeAt codePointAt concat endsWith includes indexOf lastIndexOf match matchAll normalize padEnd padStart repeat replace replaceAll search slice split startsWith substr substring toLowerCase toString toUpperCase trim trimEnd trimStart";

/// `xs["slice"]`, `chr[name]`: a built-in method read as a value, which keeps
/// what it was read from.
fn own_method(of: &V, names: &str, name: &str) -> V {
    if !names.split(' ').any(|n| n == name) {
        return V::Nil;
    }
    let (of, name) = (of.clone(), name.to_string());
    fun(move |args: Vec<V>| method(&of, &name, &args))
}

pub fn get(obj: &V, key: &V) -> R {
    // A caught error's `name` and `message`; it has no `code` of its own.
    if let V::Exc(e) = obj {
        let (name, _) = exception_parts(&e.message);
        return Ok(match &*to_str(key) {
            "name" => s(name),
            "message" => s(&e.message),
            "stack" => s(&e.stack),
            _ => V::Nil,
        });
    }
    // A date's methods, read as values (`d.getTime`, then called).
    if crate::jsdate::time_of(obj).is_some() {
        let k = to_str(key);
        return Ok(if crate::jsdate::is_method(&k) { crate::jsdate::bound(obj, &k) } else { V::Nil });
    }
    // A regular expression's flags as JavaScript names them.
    if let Some((_, flags)) = regex_parts(obj) {
        let flag = |c: char| Ok(V::Bool(flags.contains(c)));
        match &*to_str(key) {
            "global" => return flag('g'),
            "ignoreCase" => return flag('i'),
            "multiline" => return flag('m'),
            "sticky" => return flag('y'),
            "unicode" => return flag('u'),
            "dotAll" => return flag('s'),
            _ => {}
        }
    }
    if let Some((is_set, items)) = collection_of(obj) {
        return Ok(if to_str(key) == "size" { V::Float((items.len() / if is_set { 1 } else { 2 }) as f64) } else { V::Nil });
    }
    // A value's prototype: a port never changes one, so an empty record.
    // (One it holds as its own key, an object with no prototype's: that.)
    if !matches!(obj, V::Nil) && !is_null(obj) && to_str(key) == "__proto__" && !matches!(obj, V::Rec(r) if r.borrow().iter().any(|(k, _)| &**k == "__proto__")) {
        return Ok(crate::value::rec(vec![]));
    }
    // `x.constructor` of a value that isn't a record: a function, as in JavaScript.
    if !matches!(obj, V::Nil | V::Rec(_)) && !is_null(obj) && to_str(key) == "constructor" {
        return Ok(crate::value::fun(|_| Ok(V::Nil)));
    }
    Ok(match obj {
        V::List(items) => match index(key) {
            Some(i) => items.get(i).unwrap_or(V::Nil),
            None if to_str(key) == "length" => V::Float(items.len() as f64),
            None => list_field(items, &to_str(key)).unwrap_or_else(|| own_method(obj, LIST_METHODS, &to_str(key))),
        },
        V::Str(_) => match index(key) {
            Some(i) => utf16(obj).get(i).map(|u| string(String::from_utf16_lossy(&[*u]))).unwrap_or(V::Nil),
            None if to_str(key) == "length" => V::Float(utf16(obj).len() as f64),
            None => own_method(obj, TEXT_METHODS, &to_str(key)),
        },
        V::Fun(f) => {
            let k = to_str(key);
            let own = f.3.borrow().as_ref().and_then(|own| if let V::Rec(r) = own { r.borrow().get(&k).cloned() } else { None });
            match own {
                Some(x) => x,
                None if k == "length" => V::Float(f.1 as f64),
                None => V::Nil,
            }
        }
        V::Int(_) | V::Float(_) | V::Bool(_) => own_method(obj, "toString", &to_str(key)),
        V::Rec(r) => {
            let k = to_str(key);
            let own = r.borrow().get(&k).cloned();
            match own {
                Some(x) => x,
                // A method of its class, read as a value: it keeps the object.
                None => match class_method(obj, &k) {
                    Some(m) => {
                        let this = obj.clone();
                        crate::value::fun(move |args| {
                            let mut all = vec![this.clone()];
                            all.extend(args);
                            crate::value::call(&m, all)
                        })
                    }
                    None => V::Nil,
                },
            }
        }
        // An object of a Damn class: its field, what a getter gives, or a
        // method (which keeps the object).
        V::Obj(o) => {
            let k = to_str(key);
            let own = o.fields.borrow().iter().find(|(n, _)| **n == *k).map(|(_, x)| x.clone());
            match own {
                Some(x) => x,
                None => {
                    if let Some(m) = crate::value::find_method(o.ty, &format!("get:{}", k)) {
                        return (m.0)(obj.clone(), vec![]);
                    }
                    match crate::value::find_method(o.ty, &k) {
                        Some(m) => {
                            let this = obj.clone();
                            crate::value::fun(move |args| (m.0)(this.clone(), args))
                        }
                        None => V::Nil,
                    }
                }
            }
        }
        V::Nil => return panic(format!("Cannot read properties of undefined (reading '{}')", to_str(key))),
        other if is_null(other) => return panic(format!("Cannot read properties of null (reading '{}')", to_str(key))),
        _ => V::Nil,
    })
}

thread_local! {
    /// The named fields a port gives a list (`tokens.links`, a match's
    /// `index`), by the list's address. (A list's Weak keeps its address
    /// from being reused; dead ones are dropped as the table grows.)
    static LIST_FIELDS: std::cell::RefCell<(std::collections::HashMap<usize, (std::rc::Weak<crate::list::ListCell>, Vec<(String, V)>)>, usize)> = std::cell::RefCell::new((std::collections::HashMap::new(), 64));
}

fn list_field(items: &std::rc::Rc<crate::list::ListCell>, key: &str) -> Option<V> {
    LIST_FIELDS.with(|l| {
        let l = l.borrow();
        let (_, fields) = l.0.get(&(std::rc::Rc::as_ptr(items) as usize))?;
        fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    })
}

fn set_list_field(items: &std::rc::Rc<crate::list::ListCell>, key: &str, value: V) {
    LIST_FIELDS.with(|l| {
        let mut l = l.borrow_mut();
        let (table, limit) = &mut *l;
        let at = std::rc::Rc::as_ptr(items) as usize;
        if !table.contains_key(&at) && table.len() >= *limit {
            table.retain(|_, (w, _)| w.strong_count() > 0);
            *limit = (table.len() * 2).max(64);
        }
        let (_, fields) = table.entry(at).or_insert_with(|| (std::rc::Rc::downgrade(items), Vec::new()));
        match fields.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => fields.push((key.to_string(), value)),
        }
    });
}

pub fn set(obj: &V, key: &V, value: V) -> R {
    match obj {
        V::List(items) => match index(key) {
            Some(i) => {
                let n = items.len();
                if i < n {
                    items.set(i, value.clone());
                } else {
                    // (Straight after the last one is a push; past it, empty places first.)
                    if i > n {
                        items.borrow_mut().resize(i, V::Nil);
                    }
                    items.push(value.clone());
                }
            }
            // A named field, as `tokens.links = {}`: beside the items, as in JavaScript.
            None => set_list_field(items, &to_str(key), value.clone()),
        },
        V::Rec(r) => {
            let k = to_str(key);
            r.borrow_mut().put(&k, value.clone());
        }
        V::Obj(_) => return crate::value::set_field_r(obj, &to_str(key), value),
        // A function's own field (`f.cache = {}`), as in JavaScript.
        V::Fun(f) => {
            let own = f.3.borrow_mut().get_or_insert_with(|| crate::value::rec(vec![])).clone();
            return set(&own, key, value);
        }
        other => return panic(format!("Cannot set properties of {} (setting '{}')", type_of(other), to_str(key))),
    }
    Ok(value)
}

/// `list.filter(f)`, `every`, `some`, `forEach`: f gets (item, index, list).
/// `xs.reduce(f, start)` (start: `[]` when not given) and `reduceRight`.
fn reduce(xs: &V, f: &V, start: &V, right: bool) -> R {
    let V::List(items) = xs else { return thrown(format!("TypeError: {}.reduce is not a function", to_str(xs))) };
    let items: Vec<V> = items.to_vec();
    let order: Vec<usize> = if right { (0..items.len()).rev().collect() } else { (0..items.len()).collect() };
    let given = match start {
        V::List(s) => s.get(0),
        _ => None,
    };
    let (mut acc, skip) = match given {
        Some(s) => (s, 0),
        None => match order.first() {
            Some(&i) => (items[i].clone(), 1),
            None => return thrown("TypeError: Reduce of empty array with no initial value"),
        },
    };
    for &i in &order[skip..] {
        acc = crate::value::call(f, vec![acc, items[i].clone(), V::Float(i as f64), xs.clone()])?;
    }
    Ok(acc)
}

fn each(name: &str, xs: &V, f: &V) -> R {
    let V::List(items) = xs else { return panic(format!("{} needs a list, got {}", name, type_of(xs))) };
    let items: Vec<V> = items.to_vec();
    let mut kept = Vec::new();
    for (i, x) in items.iter().enumerate() {
        let r = truthy(&crate::value::call(f, vec![x.clone(), V::Float(i as f64), xs.clone()])?);
        match name {
            "filter" if r => kept.push(x.clone()),
            "every" if !r => return Ok(V::Bool(false)),
            "some" if r => return Ok(V::Bool(true)),
            "find" if r => return Ok(x.clone()),
            "findIndex" if r => return Ok(V::Float(i as f64)),
            _ => {}
        }
    }
    Ok(match name {
        "findIndex" => V::Float(-1.0),
        "filter" => list(kept),
        "every" => V::Bool(true),
        "some" => V::Bool(false),
        _ => V::Nil,
    })
}

/// `list.sort(compare)`: in place and stable, as JavaScript's is; without
/// `compare`, by the items as text.
fn sort(xs: &V, f: &V) -> R {
    let V::List(items) = xs else { return panic(format!("sort needs a list, got {}", type_of(xs))) };
    let mut v: Vec<V> = items.to_vec();
    // A merge sort, so a comparison that fails can stop it.
    fn merge(v: &mut Vec<V>, less: &mut dyn FnMut(&V, &V) -> Result<bool, Ctl>) -> Result<(), Ctl> {
        if v.len() < 2 {
            return Ok(());
        }
        let right = v.split_off(v.len() / 2);
        let mut left = std::mem::take(v);
        let mut right = right;
        merge(&mut left, less)?;
        merge(&mut right, less)?;
        let (mut i, mut j) = (0, 0);
        while i < left.len() && j < right.len() {
            // Take from the right only if it's strictly before: stable.
            if less(&right[j], &left[i])? {
                v.push(right[j].clone());
                j += 1;
            } else {
                v.push(left[i].clone());
                i += 1;
            }
        }
        v.extend_from_slice(&left[i..]);
        v.extend_from_slice(&right[j..]);
        Ok(())
    }
    let mut less = |a: &V, b: &V| -> Result<bool, Ctl> {
        // undefined goes last, uncompared.
        match (a, b) {
            (_, V::Nil) => return Ok(!matches!(a, V::Nil)),
            (V::Nil, _) => return Ok(false),
            _ => {}
        }
        if matches!(f, V::Nil) {
            return Ok(to_str(a).encode_utf16().lt(to_str(b).encode_utf16()));
        }
        Ok(number(&crate::value::call(f, vec![a.clone(), b.clone()])?) < 0.0)
    };
    merge(&mut v, &mut less)?;
    *items.borrow_mut() = v;
    Ok(xs.clone())
}

/// `text.indexOf(part, from)` or `list.indexOf(item, from)`.
/// Node's `path.extname(p)`: the last part's `.ext`, or "" (for `.bashrc`
/// too). Slashes at the end don't count.
fn extname(p: &str) -> String {
    let p = p.trim_end_matches('/');
    let base = p.rsplit('/').next().unwrap_or(p);
    match base.rfind('.') {
        Some(i) if i > 0 && base != ".." => base[i..].to_string(),
        _ => String::new(),
    }
}

/// `t.lastIndexOf(x, from)`: the last match at or before `from`.
fn last_index_of(target: &V, x: &V, from: &V) -> f64 {
    match target {
        V::List(items) => {
            let items = items.borrow();
            let n = items.len() as f64;
            let from = if matches!(from, V::Nil) { n - 1.0 } else { integer(from) };
            let start = if from < 0.0 { n + from } else { from.min(n - 1.0) };
            if start < 0.0 {
                return -1.0;
            }
            let found = |a: &V| match (a, x) {
                (V::Int(_) | V::Float(_), V::Int(_) | V::Float(_)) => number(a) == number(x),
                _ => same(a, x),
            };
            (0..=start as usize).rev().find(|&i| found(&items[i])).map_or(-1.0, |i| i as f64)
        }
        other => {
            let hay: Vec<u16> = to_str(other).encode_utf16().collect();
            let needle: Vec<u16> = to_str(x).encode_utf16().collect();
            // A missing or NaN position is the end.
            let at = if matches!(from, V::Nil) || number(from).is_nan() { f64::INFINITY } else { number(from).trunc() };
            if needle.len() > hay.len() {
                return -1.0;
            }
            let start = at.max(0.0).min((hay.len() - needle.len()) as f64) as usize;
            (0..=start).rev().find(|&i| hay[i..i + needle.len()] == needle[..]).map_or(-1.0, |i| i as f64)
        }
    }
}

/// A built-in method of text or a list, as JavaScript has it. Text is
/// counted in UTF-16 units, as JavaScript counts it.
/// A port's `new Set()` or `new Map()`: a record whose one hidden field holds
/// a set's values, or a map's keys and values one after the other, in the
/// order they came.
fn collection(kind: &str, init: &V) -> V {
    let is_set = kind == "set";
    let mut items: Vec<V> = Vec::new();
    let from = match init {
        V::Nil => vec![],
        c if collection_of(c).is_some() => match crate::jscompat::call("iterate", std::slice::from_ref(c)) {
            Some(Ok(V::List(xs))) => xs.to_vec(),
            _ => vec![],
        },
        V::List(xs) => xs.to_vec(),
        V::Str(t) => t.chars().map(|c| string(c.to_string())).collect(),
        _ => vec![],
    };
    for x in from {
        if is_set {
            if !items.iter().any(|y| same_value(y, &x)) {
                items.push(x);
            }
        } else {
            let (k, val) = match &x {
                V::List(p) => (p.get(0).unwrap_or(V::Nil), p.get(1).unwrap_or(V::Nil)),
                _ => (V::Nil, V::Nil),
            };
            match items.chunks(2).position(|p| same_value(&p[0], &k)) {
                Some(i) => items[i * 2 + 1] = val,
                None => items.extend([k, val]),
            }
        }
    }
    rec(vec![(if is_set { "\u{0}set" } else { "\u{0}map" }, list(items))])
}

/// A set (true) or a map, and its items, if `v` is one.
fn collection_of(v: &V) -> Option<(bool, std::rc::Rc<crate::list::ListCell>)> {
    let V::Rec(r) = v else { return None };
    let r = r.borrow();
    if r.len() != 1 {
        return None;
    }
    let (k, x) = &r[0];
    match (&**k, x) {
        ("\u{0}set", V::List(items)) => Some((true, items.clone())),
        ("\u{0}map", V::List(items)) => Some((false, items.clone())),
        _ => None,
    }
}

/// `a === b`: lists, records and objects by identity, the rest by value.
fn same(a: &V, b: &V) -> bool {
    use std::rc::Rc;
    match (a, b) {
        (V::List(x), V::List(y)) | (V::Set(x), V::Set(y)) => Rc::ptr_eq(x, y),
        (V::Rec(x), V::Rec(y)) => Rc::ptr_eq(x, y) || (is_null(a) && is_null(b)),
        (V::Obj(x), V::Obj(y)) => Rc::ptr_eq(x, y),
        _ => eq(a, b),
    }
}

/// `a == b`: undefined and null alike, and text, numbers and Bools compared
/// as numbers when they differ.
fn like(a: &V, b: &V) -> bool {
    let nothing = |v: &V| matches!(v, V::Nil) || is_null(v);
    if nothing(a) || nothing(b) {
        return nothing(a) && nothing(b);
    }
    let plain = |v: &V| matches!(v, V::Str(_) | V::Int(_) | V::Float(_) | V::Bool(_));
    match (plain(a), plain(b)) {
        (false, false) => same(a, b),
        (true, true) if matches!((a, b), (V::Str(_), V::Str(_))) => eq(a, b),
        (true, true) => number(a) == number(b),
        (false, true) => like(&string(to_str(a)), b),
        (true, false) => like(a, &string(to_str(b))),
    }
}

/// JavaScript's SameValueZero: lists and records by identity, the rest by value.
fn same_value(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::List(x), V::List(y)) => std::rc::Rc::ptr_eq(x, y),
        (V::Rec(x), V::Rec(y)) => std::rc::Rc::ptr_eq(x, y),
        (V::Int(x), V::Float(y)) | (V::Float(y), V::Int(x)) => *x as f64 == *y,
        (V::Float(x), V::Float(y)) => x == y || (x.is_nan() && y.is_nan()),
        _ => eq(a, b),
    }
}

fn collection_method(t: &V, is_set: bool, items: &std::rc::Rc<crate::list::ListCell>, name: &str, a: &[V]) -> R {
    let v = |i: usize| a.get(i).cloned().unwrap_or(V::Nil);
    let step = if is_set { 1 } else { 2 };
    let find = |k: &V| items.to_vec().iter().step_by(step).position(|x| same_value(x, k));
    Ok(match name {
        "has" => V::Bool(find(&v(0)).is_some()),
        "add" if is_set => {
            if find(&v(0)).is_none() {
                items.borrow_mut().push(v(0));
            }
            t.clone()
        }
        "set" if !is_set => {
            match find(&v(0)) {
                Some(i) => items.borrow_mut()[i * 2 + 1] = v(1),
                None => items.borrow_mut().extend([v(0), v(1)]),
            }
            t.clone()
        }
        "get" => match find(&v(0)) {
            Some(i) if !is_set => items.borrow()[i * 2 + 1].clone(),
            _ => V::Nil,
        },
        "delete" => match find(&v(0)) {
            Some(i) => {
                items.borrow_mut().drain(i * step..i * step + step);
                V::Bool(true)
            }
            None => V::Bool(false),
        },
        "clear" => {
            items.borrow_mut().clear();
            V::Nil
        }
        "keys" => list(items.to_vec().iter().step_by(step).cloned().collect()),
        "values" => list(if is_set { items.to_vec() } else { items.to_vec().iter().skip(1).step_by(2).cloned().collect() }),
        "entries" => list(if is_set { items.to_vec().iter().map(|x| list(vec![x.clone(), x.clone()])).collect() } else { items.borrow().chunks(2).map(|p| list(p.to_vec())).collect() }),
        "forEach" => {
            let all = items.to_vec();
            for p in all.chunks(step) {
                let (k, x) = (p[0].clone(), p.get(1).cloned().unwrap_or_else(|| p[0].clone()));
                crate::value::call(&v(0), vec![x, k, t.clone()])?;
            }
            V::Nil
        }
        _ => return thrown(format!("TypeError: {} is not a function", name)),
    })
}

/// `text.matchAll(re)`'s matches (a record of its own, gone through by
/// `next()` or a `for ... of`), and how many were gone through.
fn matches_of(v: &V) -> Option<(std::rc::Rc<crate::list::ListCell>, usize)> {
    let V::Rec(r) = v else { return None };
    let r = r.borrow();
    let items = r.iter().find(|(k, _)| &**k == "\u{0}matches").and_then(|(_, x)| match x {
        V::List(xs) => Some(xs.clone()),
        _ => None,
    })?;
    let at = r.iter().find(|(k, _)| &**k == "\u{0}at").map(|(_, x)| integer(x) as usize).unwrap_or(0);
    Some((items, at))
}

/// `text.matchAll(re)`: each match a record of its groups (`0`, `1`...)
/// with `index`, `input` and `length`.
fn match_all(text: &V, re: &V) -> R {
    let Some((pattern, flags)) = regex_parts(re).filter(|(_, f)| f.contains('g')) else {
        return thrown("TypeError: String.prototype.matchAll called with a non-global RegExp argument".to_string());
    };
    let input = to_str(text);
    let start = match get(re, &s("lastIndex"))? {
        V::Nil => V::Float(0.0),
        n => n,
    };
    let state = crate::value::rec(vec![("lastIndex", start), ("index", V::Float(0.0))]);
    let mut items = Vec::new();
    loop {
        let V::List(groups) = exec_from(&state, &pattern, &flags, &input)? else { break };
        let groups = groups.borrow().clone();
        let empty = groups.first().is_some_and(|g| to_str(g).is_empty());
        let mut fields: Vec<(String, V)> = groups.iter().enumerate().map(|(i, g)| (i.to_string(), g.clone())).collect();
        fields.push(("length".into(), V::Float(groups.len() as f64)));
        fields.push(("index".into(), get(&state, &s("index"))?));
        fields.push(("input".into(), string(input.clone())));
        items.push(crate::value::rec(fields.iter().map(|(k, x)| (k.as_str(), x.clone())).collect()));
        if empty {
            let last = integer(&get(&state, &s("lastIndex"))?);
            set(&state, &s("lastIndex"), V::Float(last + 1.0))?;
        }
    }
    Ok(crate::value::rec(vec![("\u{0}matches", list(items)), ("\u{0}at", V::Float(0.0))]))
}

fn method(t: &V, name: &str, a: &[V]) -> R {
    if name == "next" {
        if let Some((items, at)) = matches_of(t) {
            let item = items.get(at);
            set(t, &s("\u{0}at"), V::Float((at + 1) as f64))?;
            return Ok(match item {
                Some(x) => crate::value::rec(vec![("value", x), ("done", V::Bool(false))]),
                None => crate::value::rec(vec![("value", V::Nil), ("done", V::Bool(true))]),
            });
        }
    }
    // A method of a ported class (one it extends).
    if let Some(m) = class_method(t, name) {
        let mut all = vec![t.clone()];
        all.extend(a.iter().cloned());
        return crate::value::call(&m, all);
    }
    // `n.toString(16)`, `flag.toString()`: any value's.
    if name == "toString" && !matches!(t, V::Rec(_)) && crate::jsdate::time_of(t).is_none() {
        return match a.first() {
            Some(r) if matches!(t, V::Int(_) | V::Float(_)) => call("radix", &[t.clone(), r.clone()]).unwrap_or(Ok(V::Nil)),
            _ => Ok(s(&to_str(t))),
        };
    }
    // An object's own function (`obj.replace(a, b)` on `{replace: ...}`), or a function's.
    if let V::Rec(_) | V::Fun(_) = t {
        if let Ok(f @ V::Fun(_)) = get(t, &s(name)) {
            return call_with(&f, t, crate::value::list(a.to_vec()));
        }
    }
    if crate::jsdate::time_of(t).is_some() {
        return crate::jsdate::method(t, name, a);
    }
    if let Some((is_set, items)) = collection_of(t) {
        return collection_method(t, is_set, &items, name, a);
    }
    let v = |i: usize| a.get(i).cloned().unwrap_or(V::Nil);
    // A regular expression's own methods.
    if let Some((pattern, flags)) = regex_parts(t) {
        let text = to_str(&v(0));
        let found = if flags.contains('g') || flags.contains('y') { exec_from(t, &pattern, &flags, &text)? } else { exec(&pattern, &flags, &text)? };
        return Ok(match name {
            "exec" => found,
            "test" => V::Bool(!matches!(found, V::Nil)),
            _ => return thrown(format!("TypeError: {} is not a function", name)),
        });
    }
    if matches!(t, V::Str(_)) && matches!(name, "replace" | "replaceAll" | "match" | "search" | "split") {
        let text = to_str(t);
        // The pattern: a regular expression, or text (as itself to replace or
        // split by; as a pattern to match or search).
        let (pattern, flags) = match regex_parts(&v(0)) {
            Some(p) => p,
            None if matches!(name, "match" | "search") => (to_str(&v(0)), String::new()),
            None if matches!(v(0), V::Nil) && name == "split" => return Ok(list(vec![string(text)])),
            None => (escape_regex(&to_str(&v(0))), if name == "replaceAll" { "g".into() } else { String::new() }),
        };
        return match name {
            "replace" | "replaceAll" => replace_with(&text, &pattern, &flags, &v(1)),
            "search" => {
                let r = regex(&pattern, &flags)?;
                Ok(V::Float(match r.find(&text) {
                    Ok(Some(m)) => text[..m.start()].encode_utf16().count() as f64,
                    _ => -1.0,
                }))
            }
            "match" if flags.contains('g') => {
                let r = regex(&pattern, &flags)?;
                let mut all = Vec::new();
                let mut at = 0;
                while at <= text.len() {
                    let Ok(Some(m)) = r.find_from_pos(&text, at) else { break };
                    all.push(s(m.as_str()));
                    at = if m.end() == m.start() { m.end() + text[m.end()..].chars().next().map_or(1, |c| c.len_utf8()) } else { m.end() };
                }
                Ok(if all.is_empty() { V::Nil } else { list(all) })
            }
            "match" => exec(&pattern, &flags, &text),
            _ => split_regex(&text, &pattern, &flags, &v(1)),
        };
    }
    let given = |i: usize| a.get(i).is_some_and(|x| !matches!(x, V::Nil));
    // A position from the start, or from the end when negative, kept in 0..=len.
    let place = |x: &V, len: usize, d: usize| -> usize {
        if matches!(x, V::Nil) {
            return d;
        }
        let i = integer(x);
        (if i < 0.0 { (len as f64 + i).max(0.0) } else { i.min(len as f64) }) as usize
    };
    if let V::List(items) = t {
        let len = items.len();
        return Ok(match name {
            "includes" => V::Bool(index_of(t, &v(0), &v(1)) >= 0.0),
            "at" => {
                let i = integer(&v(0));
                let i = if i < 0.0 { len as f64 + i } else { i };
                if i < 0.0 || i >= len as f64 { V::Nil } else { items.get(i as usize).unwrap_or(V::Nil) }
            }
            "concat" => {
                let mut out = items.to_vec();
                for x in a {
                    match x {
                        V::List(more) => out.extend(more.to_vec().into_iter()),
                        other => out.push(other.clone()),
                    }
                }
                list(out)
            }
            "keys" => list((0..items.len()).map(|i| V::Float(i as f64)).collect()),
            "values" => list(items.to_vec()),
            "entries" => list(items.to_vec().iter().enumerate().map(|(i, x)| list(vec![V::Float(i as f64), x.clone()])).collect()),
            "flat" => {
                let mut out = Vec::new();
                for x in items.to_vec().iter() {
                    match x {
                        V::List(more) => out.extend(more.to_vec().into_iter()),
                        other => out.push(other.clone()),
                    }
                }
                list(out)
            }
            "reverse" => {
                items.borrow_mut().reverse();
                t.clone()
            }
            "toReversed" => list(items.to_vec().iter().rev().cloned().collect()),
            "toSorted" => return sort(&list(items.to_vec()), &v(0)),
            "toSpliced" => {
                let copy = list(items.to_vec());
                method(&copy, "splice", a)?;
                copy
            }
            "with" => {
                let at = integer(&v(0));
                let at = if at < 0.0 { at + len as f64 } else { at };
                if at < 0.0 || at >= len as f64 {
                    return thrown("RangeError: Invalid index : ".to_string() + &to_str(&v(0)));
                }
                let copy = items.to_vec();
                let out = list(copy);
                set(&out, &V::Int(at as i64), v(1))?;
                out
            }
            "copyWithin" => {
                let (to, from, end) = (place(&v(0), len, 0), place(&v(1), len, 0), place(&v(2), len, len));
                let part: Vec<V> = items.to_vec()[from.min(end)..end].to_vec();
                for (i, x) in part.into_iter().take(len - to).enumerate() {
                    items.set(to + i, x);
                }
                t.clone()
            }
            "valueOf" => t.clone(),
            "pop" => items.pop().unwrap_or(V::Nil),
            "shift" => {
                if len == 0 { V::Nil } else { items.remove(0) }
            }
            "push" => {
                a.iter().for_each(|x| items.push(x.clone()));
                V::Float(items.len() as f64)
            }
            "unshift" => {
                let mut b = items.borrow_mut();
                for (i, x) in a.iter().enumerate() {
                    b.insert(i, x.clone());
                }
                V::Float(b.len() as f64)
            }
            // A typed array's: another list's numbers written over its own.
            "set" => {
                let from: Vec<V> = match v(0) {
                    V::List(l) => l.to_vec(),
                    x => return thrown(format!("TypeError: {} is not a list", to_str(&x))),
                };
                let at = integer(&v(1));
                if at < 0.0 || at as usize + from.len() > len {
                    return thrown("RangeError: offset is out of bounds".to_string());
                }
                let mut b = items.borrow_mut();
                for (i, x) in from.into_iter().enumerate() {
                    b[at as usize + i] = x;
                }
                V::Nil
            }
            "fill" => {
                let (from, to) = (place(&v(1), len, 0), place(&v(2), len, len));
                let mut b = items.borrow_mut();
                for i in from..to.max(from) {
                    b[i] = v(0);
                }
                drop(b);
                t.clone()
            }
            "splice" => {
                let start = place(&v(0), len, 0);
                let count = if a.len() < 2 { len - start } else { (integer(&v(1)).max(0.0) as usize).min(len - start) };
                let mut b = items.borrow_mut();
                let removed: Vec<V> = b.splice(start..start + count, a.iter().skip(2).cloned()).collect();
                list(removed)
            }
            "reduce" | "reduceRight" => return reduce(t, &v(0), &list(a.iter().skip(1).cloned().collect()), name == "reduceRight"),
            // The rest are the functions of the same names.
            "slice" | "sort" | "map" | "filter" | "every" | "some" | "find" | "findIndex" | "forEach" | "indexOf" | "lastIndexOf" | "join" => {
                return call(name, &[t.clone(), v(0), v(1)]).unwrap_or(Ok(V::Nil));
            }
            _ => return thrown(format!("TypeError: {} is not a function", name)),
        });
    }
    let V::Str(_) = t else { return thrown(format!("TypeError: {} is not a function", name)) };
    let text = to_str(t);
    let units: Vec<u16> = text.encode_utf16().collect();
    let from_units = |u: &[u16]| String::from_utf16_lossy(u);
    let pad = |start: bool| -> V {
        let want = integer(&v(0)).max(0.0) as usize;
        let fill: Vec<u16> = if given(1) { to_str(&v(1)).encode_utf16().collect() } else { vec![32] };
        if want <= units.len() || fill.is_empty() {
            return string(text.clone());
        }
        let extra: Vec<u16> = fill.iter().cycle().take(want - units.len()).cloned().collect();
        let all = if start { [extra, units.clone()].concat() } else { [units.clone(), extra].concat() };
        string(from_units(&all))
    };
    let space = |c: char| c.is_whitespace() || c == '\u{feff}';
    Ok(match name {
        "includes" => V::Bool(index_of(t, &v(0), &v(1)) >= 0.0),
        "charAt" => {
            let i = if given(0) { integer(&v(0)) } else { 0.0 };
            if i < 0.0 || i >= units.len() as f64 { s("") } else { string(from_units(&units[i as usize..i as usize + 1])) }
        }
        "at" => {
            let i = integer(&v(0));
            let i = if i < 0.0 { units.len() as f64 + i } else { i };
            if i < 0.0 || i >= units.len() as f64 { V::Nil } else { string(from_units(&units[i as usize..i as usize + 1])) }
        }
        "codePointAt" => {
            let i = if given(0) { integer(&v(0)) } else { 0.0 };
            if i < 0.0 || i >= units.len() as f64 {
                V::Nil
            } else {
                let i = i as usize;
                let (hi, lo) = (units[i] as u32, units.get(i + 1).copied().unwrap_or(0) as u32);
                V::Float(if (0xD800..0xDC00).contains(&hi) && (0xDC00..0xE000).contains(&lo) { 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00) } else { hi } as f64)
            }
        }
        "padStart" => pad(true),
        "padEnd" => pad(false),
        "repeat" => {
            let n = integer(&v(0));
            if n < 0.0 || n.is_infinite() {
                return panic("RangeError: Invalid count value");
            }
            string(text.repeat(n as usize))
        }
        "trimStart" | "trimLeft" => string(text.trim_start_matches(space).to_string()),
        "trimEnd" | "trimRight" => string(text.trim_end_matches(space).to_string()),
        "concat" => string(a.iter().fold(text.clone(), |acc, x| acc + &to_str(x))),
        "trim" => string(text.trim_matches(space).to_string()),
        "valueOf" => t.clone(),
        "startsWith" => {
            let (part, at) = (to_str(&v(0)).encode_utf16().collect::<Vec<u16>>(), (integer(&v(1)).max(0.0) as usize).min(units.len()));
            V::Bool(units[at..].starts_with(&part))
        }
        "endsWith" => {
            let (part, end) = (to_str(&v(0)).encode_utf16().collect::<Vec<u16>>(), if given(1) { (integer(&v(1)).max(0.0) as usize).min(units.len()) } else { units.len() });
            V::Bool(units[..end].ends_with(&part))
        }
        "normalize" => {
            let form = if given(0) { to_str(&v(0)) } else { "NFC".into() };
            match crate::normal::normalize(&text, &form) {
                Some(made) => string(made),
                None => return thrown("RangeError: The normalization form should be one of NFC, NFD, NFKC, NFKD."),
            }
        }
        "toLowerCase" => string(text.to_lowercase()),
        "toUpperCase" => string(text.to_uppercase()),
        "toLocaleLowerCase" if turkic(&v(0)) => string(text.replace('İ', "i").replace('I', "ı").to_lowercase()),
        "toLocaleUpperCase" if turkic(&v(0)) => string(text.replace('i', "İ").to_uppercase()),
        "toLocaleUpperCase" if language(&v(0)) == "el" => string(greek_upper(&text)),
        "toLocaleLowerCase" => string(text.to_lowercase()),
        "toLocaleUpperCase" => string(text.to_uppercase()),
        "matchAll" => return match_all(&V::Str(text.as_str().into()), &v(0)),
        "localeCompare" => {
            let other = to_str(&v(0));
            V::Float(match text.cmp(&other) {
                std::cmp::Ordering::Less => -1.0,
                std::cmp::Ordering::Equal => 0.0,
                std::cmp::Ordering::Greater => 1.0,
            })
        }
        "slice" | "substr" | "substring" | "charCodeAt" | "indexOf" | "lastIndexOf" | "split" => return call(name, &[t.clone(), v(0), v(1)]).unwrap_or(Ok(V::Nil)),
        _ => return thrown(format!("TypeError: {} is not a function", name)),
    })
}

/// A regular expression as a value: a record with its pattern and flags,
/// and `lastIndex` for one with `g` or `y`.
fn regex_value(pattern: &str, flags: &str) -> V {
    rec(vec![("__re", V::Bool(true)), ("source", s(pattern)), ("flags", s(flags)), ("lastIndex", V::Float(0.0)), ("index", V::Float(0.0))])
}

fn regex_parts(v: &V) -> Option<(String, String)> {
    let V::Rec(r) = v else { return None };
    let r = r.borrow();
    let field = |k: &str| r.iter().find(|(n, _)| &**n == k).map(|(_, v)| v.clone());
    if !matches!(field("__re"), Some(V::Bool(true))) {
        return None;
    }
    Some((to_str(&field("source")?), to_str(&field("flags")?)))
}

/// Text as a pattern that matches only itself.
fn escape_regex(t: &str) -> String {
    let mut out = String::new();
    for c in t.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text.replace(pattern, replacement)`, the replacement text (with `$1`
/// and the rest) or a function given the match, its groups, where it starts
/// (in UTF-16 units) and the whole text.
fn replace_with(text: &str, pattern: &str, flags: &str, with: &V) -> R {
    let r = regex(pattern, flags)?;
    let mut out = String::new();
    let mut last = 0;
    let mut at = 0;
    while at <= text.len() {
        let c = match r.captures_from_pos(text, at) {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(e) => return panic(format!("the regular expression /{}/ failed: {}", pattern, e)),
        };
        let m = c.get(0).expect("a match has group 0");
        out.push_str(&text[last..m.start()]);
        match with {
            V::Fun(_) => {
                let mut args: Vec<V> = c.iter().map(|g| g.map(|m| s(m.as_str())).unwrap_or(V::Nil)).collect();
                args.push(V::Float(text[..m.start()].encode_utf16().count() as f64));
                args.push(s(text));
                out.push_str(&to_str(&crate::value::call(with, args)?));
            }
            other => expand(&to_str(other), &c, text, m.start(), m.end(), &mut out),
        }
        last = m.end();
        if !flags.contains('g') {
            break;
        }
        at = if m.end() == m.start() { m.end() + text[m.end()..].chars().next().map_or(1, |ch| ch.len_utf8()) } else { m.end() };
    }
    out.push_str(&text[last.min(text.len())..]);
    Ok(string(out))
}

/// `text.split(pattern, limit)` by a regular expression: its groups go in too.
fn split_regex(text: &str, pattern: &str, flags: &str, limit: &V) -> R {
    let r = regex(pattern, flags)?;
    let limit = if matches!(limit, V::Nil) { usize::MAX } else { integer(limit).max(0.0) as usize };
    let groups = |c: &fancy_regex::Captures<'_, str>| -> Vec<V> { c.iter().skip(1).map(|g| g.map(|m| s(m.as_str())).unwrap_or(V::Nil)).collect() };
    if text.is_empty() {
        return Ok(list(match r.captures(text) {
            Ok(Some(_)) => vec![],
            _ => vec![s("")],
        }));
    }
    let next = |b: usize| b + text[b..].chars().next().map_or(1, |c| c.len_utf8());
    let mut out = Vec::new();
    let (mut p, mut q) = (0, 0);
    while q < text.len() {
        let Ok(Some(c)) = r.captures_from_pos(text, q) else { break };
        let m = c.get(0).expect("a match has group 0");
        let (start, end) = (m.start(), m.end());
        if end == start && start >= text.len() {
            break;
        }
        if end == start && start == p {
            q = next(start);
            continue;
        }
        out.push(s(&text[p..start]));
        out.extend(groups(&c));
        p = end;
        q = if end == start { next(end) } else { end };
    }
    out.push(s(&text[p..]));
    out.truncate(limit);
    Ok(list(out))
}

fn index_of(target: &V, x: &V, from: &V) -> f64 {
    let from = if matches!(from, V::Nil) { 0.0 } else { integer(from) };
    match target {
        V::List(items) => {
            let items = items.borrow();
            let start = if from < 0.0 { (items.len() as f64 + from).max(0.0) } else { from } as usize;
            let found = |a: &V| match (a, x) {
                (V::Int(_) | V::Float(_), V::Int(_) | V::Float(_)) => number(a) == number(x),
                _ => same(a, x),
            };
            items.iter().enumerate().skip(start).find(|(_, a)| found(a)).map_or(-1.0, |(i, _)| i as f64)
        }
        other => {
            let hay: Vec<u16> = to_str(other).encode_utf16().collect();
            let needle: Vec<u16> = to_str(x).encode_utf16().collect();
            let start = (from.max(0.0) as usize).min(hay.len());
            if needle.is_empty() {
                return start as f64;
            }
            (start..hay.len().saturating_sub(needle.len() - 1)).find(|&i| hay[i..i + needle.len()] == needle[..]).map_or(-1.0, |i| i as f64)
        }
    }
}

/// `/pattern/flags.exec(text)`: the match and its groups (nil for a group
/// that took no part), or nil.
fn exec(pattern: &str, flags: &str, text: &str) -> R {
    let r = regex(pattern, flags)?;
    Ok(match r.captures(text) {
        Ok(Some(c)) => match_list(&r, &c, text),
        Ok(None) => V::Nil,
        Err(e) => return panic(format!("the regular expression /{}/ failed: {}", pattern, e)),
    })
}

/// A match as `exec` gives it: its groups, with `index`, `input` and
/// `groups` (the named ones, or nil) as named fields beside them.
fn match_list(r: &fancy_regex::Regex, c: &fancy_regex::Captures<'_, str>, text: &str) -> V {
    let items = list(c.iter().map(|g| g.map(|m| s(m.as_str())).unwrap_or(V::Nil)).collect());
    if let V::List(l) = &items {
        let start = c.get(0).map(|m| m.start()).unwrap_or(0);
        set_list_field(l, "index", V::Float(text[..start].encode_utf16().count() as f64));
        set_list_field(l, "input", s(text));
        let named: Vec<(&str, V)> = r.capture_names().flatten().map(|n| (n, c.name(n).map(|m| s(m.as_str())).unwrap_or(V::Nil))).collect();
        set_list_field(l, "groups", if named.is_empty() { V::Nil } else { rec(named) });
    }
    items
}

/// `re.exec(text)` for a regular expression with `g` or `y`: from
/// `state.lastIndex` (in UTF-16 units, as JavaScript counts), which moves to
/// the match's end, or back to 0 when there's none; `state.index` is where
/// the match starts. With `y` the match must start right there.
fn exec_from(state: &V, pattern: &str, flags: &str, text: &str) -> R {
    let r = regex(pattern, flags)?;
    let last = integer(&get(state, &s("lastIndex"))?);
    let units = |b: usize| text[..b].encode_utf16().count() as f64;
    // The byte where UTF-16 unit `last` starts, if it's inside the text.
    let mut at = None;
    let mut count = 0.0;
    for (b, ch) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        if count >= last {
            at = (count == last).then_some(b);
            break;
        }
        count += ch.len_utf16() as f64;
    }
    let found = match at {
        Some(at) if last >= 0.0 => match r.captures_from_pos(text, at) {
            Ok(Some(c)) if !flags.contains('y') || c.get(0).is_some_and(|m| m.start() == at) => Some(c),
            Ok(_) => None,
            Err(e) => return panic(format!("the regular expression /{}/ failed: {}", pattern, e)),
        },
        _ => None,
    };
    match found {
        Some(c) => {
            let m = c.get(0).expect("a match has group 0");
            set(state, &s("lastIndex"), V::Float(units(m.end())))?;
            set(state, &s("index"), V::Float(units(m.start())))?;
            Ok(match_list(&r, &c, text))
        }
        None => {
            set(state, &s("lastIndex"), V::Float(0.0))?;
            Ok(V::Nil)
        }
    }
}

/// `text.replace(/pattern/flags, replacement)`: the first match, or every
/// one with `g`; `$1`, `$&`, `$$`, `` $` `` and `$'` as in JavaScript.
fn replace(text: &str, pattern: &str, flags: &str, replacement: &str) -> R {
    let r = regex(pattern, flags)?;
    let mut out = String::new();
    let mut last = 0;
    let mut at = 0;
    while at <= text.len() {
        let c = match r.captures_from_pos(text, at) {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(e) => return panic(format!("the regular expression /{}/ failed: {}", pattern, e)),
        };
        let m = c.get(0).expect("a match has group 0");
        out.push_str(&text[last..m.start()]);
        expand(replacement, &c, text, m.start(), m.end(), &mut out);
        last = m.end();
        if !flags.contains('g') {
            break;
        }
        // An empty match moves on by one character.
        at = if m.end() == m.start() { m.end() + text[m.end()..].chars().next().map_or(1, |ch| ch.len_utf8()) } else { m.end() };
    }
    out.push_str(&text[last.min(text.len())..]);
    Ok(string(out))
}

fn expand(t: &str, c: &fancy_regex::Captures<'_, str>, text: &str, start: usize, end: usize, out: &mut String) {
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] != '$' || i + 1 == b.len() {
            out.push(b[i]);
            i += 1;
            continue;
        }
        match b[i + 1] {
            '$' => out.push('$'),
            '&' => out.push_str(&text[start..end]),
            '`' => out.push_str(&text[..start]),
            '\'' => out.push_str(&text[end..]),
            d if d.is_ascii_digit() => {
                // Two digits if that's a group, else one.
                let one = d.to_digit(10).unwrap() as usize;
                let two = b.get(i + 2).and_then(|e| e.to_digit(10)).map(|e| one * 10 + e as usize);
                let (n, used) = match two {
                    Some(n) if n >= 1 && n < c.len() => (n, 3),
                    _ => (one, 2),
                };
                if n >= 1 && n < c.len() {
                    out.push_str(c.get(n).map(|m| m.as_str()).unwrap_or(""));
                    i += used;
                    continue;
                }
                out.push('$');
                out.push(d);
            }
            other => {
                out.push('$');
                out.push(other);
            }
        }
        i += 2;
    }
}

/// `x.toFixed(digits)`: rounded half away from zero on the exact value, as JavaScript does.
pub fn to_fixed(x: f64, digits: f64) -> String {
    let digits = if digits.is_nan() { 0 } else { digits.clamp(0.0, 100.0) as usize };
    if !x.is_finite() || x.abs() >= 1e21 {
        return show_number(x);
    }
    if x < 0.0 {
        let t = to_fixed(-x, digits as f64);
        return format!("-{}", t);
    }
    // Enough digits to see how to round: the digit after the last kept one.
    let long = format!("{:.*}", digits + 40, x);
    let (whole, frac) = long.split_once('.').unwrap_or((&long, ""));
    let mut kept: Vec<u8> = whole.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes().get(digits).is_some_and(|d| *d >= b'5') {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let n = kept.len() - digits;
    let (w, f) = kept.split_at(n);
    let w = String::from_utf8_lossy(w).to_string();
    if digits == 0 {
        w
    } else {
        format!("{}.{}", w, String::from_utf8_lossy(f))
    }
}

/// `parseInt(text, radix)`.
pub fn parse_int(text: &str, radix: &V) -> f64 {
    let t = text.trim_start();
    let (neg, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut r = match radix {
        V::Nil => 0,
        other => number(other) as i64,
    };
    let mut t = t;
    if (r == 0 || r == 16) && (t.starts_with("0x") || t.starts_with("0X")) {
        t = &t[2..];
        r = 16;
    }
    if r == 0 {
        r = 10;
    }
    if !(2..=36).contains(&r) {
        return f64::NAN;
    }
    let mut value = 0f64;
    let mut any = false;
    for c in t.chars() {
        match c.to_digit(r as u32) {
            Some(d) => {
                value = value * r as f64 + d as f64;
                any = true;
            }
            None => break,
        }
    }
    if !any {
        f64::NAN
    } else if neg {
        -value
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_and_parse_like_javascript() {
        assert_eq!(show_number(100.0), "100");
        assert_eq!(show_number(1.5), "1.5");
        assert_eq!(show_number(-0.0), "0");
        assert_eq!(show_number(1e21), "1e+21");
        assert_eq!(show_number(1.5e-7), "1.5e-7");
        assert_eq!(show_number(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(parse_float("  -1.5e3ms"), -1500.0);
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(parse_float("5."), 5.0);
        assert!(parse_float("ms").is_nan());
        assert_eq!(number(&s(" 12 ")), 12.0);
        assert!(number(&s("12px")).is_nan());
    }

    #[test]
    fn plus_and_exec() {
        assert_eq!(to_str(&add(&V::Int(3), &s("d"))), "3d");
        assert_eq!(to_str(&add(&V::Float(2.0), &s(" ms"))), "2 ms");
        assert!(matches!(add(&V::Int(2), &V::Int(3)), V::Int(5)));
        let Ok(m) = exec(r"^(\d+) *(ms|s)?$", "i", "10") else { panic!() };
        assert_eq!(show(&m), "[\"10\", \"10\", nil]");
        let thousands = r"\B(?=(\d{3})+(?!\d))";
        let Ok(t) = replace("1234567.89", thousands, "g", ",") else { panic!() };
        assert_eq!(show(&t), "1,234,567.89");
        let Ok(t) = replace("1.50", r"(?:\.0*|(\.[^0]+)0+)$", "", "$1") else { panic!() };
        assert_eq!(show(&t), "1.5");
        let Ok(t) = replace("2.00", r"(?:\.0*|(\.[^0]+)0+)$", "", "$1") else { panic!() };
        assert_eq!(show(&t), "2");
    }

    #[test]
    fn to_fixed_and_parse_int() {
        assert_eq!(to_fixed(1.005, 2.0), "1.00");
        assert_eq!(to_fixed(0.5, 0.0), "1");
        assert_eq!(to_fixed(2.5, 0.0), "3");
        assert_eq!(to_fixed(-1.5, 0.0), "-2");
        assert_eq!(to_fixed(9.995, 2.0), "9.99");
        assert_eq!(to_fixed(99.995, 2.0), "100.00");
        assert_eq!(to_fixed(1024.0, 2.0), "1024.00");
        assert_eq!(parse_int(" 12px", &V::Int(10)), 12.0);
        assert!(parse_int("px", &V::Int(10)).is_nan());
        assert_eq!(parse_int("0x1f", &V::Nil), 31.0);
    }
}

/// A record's keys in JavaScript's order: keys that are array indexes
/// ("0", "7", not "07" or "-1") first, smallest first, then the others as they
/// were added. `Object.keys` and `for in` give them so on every target.
fn key_order<'a, K: AsRef<str> + 'a>(keys: impl Iterator<Item = &'a K>) -> Vec<String> {
    let mut indexes: Vec<(u32, String)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for k in keys {
        let k = k.as_ref();
        match k.parse::<u32>() {
            Ok(n) if n != u32::MAX && n.to_string() == k => indexes.push((n, k.to_string())),
            _ => names.push(k.to_string()),
        }
    }
    indexes.sort_by_key(|(n, _)| *n);
    indexes.into_iter().map(|(_, k)| k).chain(names).collect()
}

/// `x.toString(radix)`, digit for digit as JavaScript (V8) writes it.
fn radix(v: f64, radix: u32) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-Infinity".into() } else { "Infinity".into() };
    }
    if v == 0.0 {
        return "0".into();
    }
    let base = f64::from(radix);
    let digit = |d: u32| char::from_digit(d, radix).unwrap_or('0');
    let x = v.abs();
    let (mut whole, mut rest) = (x.floor(), x - x.floor());
    let mut delta = (0.5 * (f64::from_bits(x.to_bits() + 1) - x)).max(f64::from_bits(1));
    let mut after: Vec<u32> = Vec::new();
    while rest >= delta {
        rest *= base;
        delta *= base;
        let d = rest as u32;
        after.push(d);
        rest -= f64::from(d);
        if (rest > 0.5 || (rest == 0.5 && d % 2 == 1)) && rest + delta > 1.0 {
            // Rounded up, which may carry into the digits before.
            loop {
                match after.pop() {
                    None => {
                        whole += 1.0;
                        break;
                    }
                    Some(last) if last + 1 < radix => {
                        after.push(last + 1);
                        break;
                    }
                    Some(_) => {}
                }
            }
            break;
        }
    }
    let mut before = Vec::new();
    while whole / base >= 9007199254740992.0 {
        whole /= base;
        before.push('0');
    }
    whole = whole.trunc();
    loop {
        let d = whole % base;
        before.push(digit(d as u32));
        whole = (whole - d) / base;
        if whole <= 0.0 {
            break;
        }
    }
    let mut out = String::from(if v < 0.0 { "-" } else { "" });
    out.extend(before.iter().rev());
    if !after.is_empty() {
        out.push('.');
        out.extend(after.iter().map(|d| digit(*d)));
    }
    out
}

/// Whether the record's class is `base` (as its module named it), or extends it.
fn extends(x: &V, base: &str) -> bool {
    let mut class = class_name(x);
    while let Some(c) = class {
        // (`js.error("TypeError", ..)` has no class in the table: an Error too.)
        let plain = plain_class(&c);
        if plain.ends_with(base) || (base == "JsError__" && ERRORS.iter().any(|e| plain.ends_with(&format!("Js{}__", e)))) {
            return true;
        }
        class = CLASSES.with(|m| m.borrow().get(&*c).and_then(|(p, _)| p.clone()));
    }
    false
}

/// JavaScript's own kinds of error.
const ERRORS: &[&str] = &["Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "EvalError", "URIError"];

/// An exception's name and message: `TypeError: x is odd` names its kind.
fn exception_parts(text: &str) -> (&str, &str) {
    match text.split_once(": ") {
        Some((name, rest)) if ERRORS.contains(&name) => (name, rest),
        _ => ("Error", text),
    }
}

/// An error as text, as JavaScript writes it.
fn error_text(name: &str, message: &str) -> String {
    match (name, message) {
        (n, "") => n.to_string(),
        ("", m) => m.to_string(),
        (n, m) => format!("{}: {}", n, m),
    }
}

fn error_field(v: &V, field: &str) -> String {
    let V::Rec(r) = v else { return String::new() };
    r.borrow().iter().find(|(k, _)| &**k == field).map(|(_, x)| to_str(x)).unwrap_or_default()
}

/// The message of a thrown error made in a ported package, if it is one.
pub fn error_message(v: &V) -> Option<String> {
    (matches!(v, V::Rec(_)) && extends(v, "JsError__")).then(|| error_field(v, "message"))
}
