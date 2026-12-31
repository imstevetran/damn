//! `pagesocket`: the browser's own WebSocket, which the `websocket` module
//! uses where a program can't open a connection itself: a WebGPU page. The
//! same rules as the JavaScript runtime's: messages that come before
//! `listen` are kept for it, and what's sent before it opens goes once it
//! does. Everywhere else there's no page, and `websocket` goes over `tcp`.

use crate::value::*;

#[cfg(not(all(target_arch = "wasm32", feature = "webgpu")))]
pub fn call(name: &str, _: &[V]) -> Option<R> {
    Some(Ok(match name {
        "available" | "later" => V::Bool(false),
        "open" => V::Int(-1),
        "send" => V::Bool(false),
        "state" => V::Str("closed".into()),
        _ => V::Nil,
    }))
}

#[cfg(all(target_arch = "wasm32", feature = "webgpu"))]
pub use page::call;

#[cfg(all(target_arch = "wasm32", feature = "webgpu"))]
mod page {
    use crate::value::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use wasm_bindgen::{closure::Closure, JsCast, JsValue};

    /// The page's side: its sockets by number, telling this side of each
    /// message (`tell(id, text)`) and close (`tell(id, null)`).
    const SOCKETS_JS: &str = r#"
const all = new Map();
return {
  open: (id, url) => {
    const p = { ws: null, queue: [], closed: false };
    all.set(id, p);
    try { p.ws = new WebSocket(url); } catch (e) { p.closed = true; return; }
    p.ws.binaryType = "arraybuffer";
    p.ws.onopen = () => { for (const m of p.queue) p.ws.send(m); p.queue = []; };
    p.ws.onmessage = (e) => tell(id, typeof e.data === "string" ? e.data : new TextDecoder().decode(new Uint8Array(e.data)));
    p.ws.onclose = () => { p.closed = true; tell(id, null); };
  },
  send: (id, m) => {
    const p = all.get(id);
    if (!p || p.closed || !p.ws) return false;
    if (p.ws.readyState === 0) p.queue.push(m); else p.ws.send(m);
    return true;
  },
  state: (id) => {
    const p = all.get(id);
    if (!p || p.closed || !p.ws) return "closed";
    return p.ws.readyState === 0 ? "connecting" : p.ws.readyState === 1 ? "open" : "closed";
  },
  close: (id) => { const p = all.get(id); if (p && p.ws && !p.closed) p.ws.close(1000); },
};
"#;

    #[derive(Default)]
    struct Socket {
        early: Vec<String>,
        on_message: Option<V>,
        on_close: Option<V>,
        closed: bool,
    }

    thread_local! {
        static SOCKETS: RefCell<HashMap<i64, Socket>> = RefCell::new(HashMap::new());
        static PAGE: Option<JsValue> = {
            let tell = Closure::<dyn FnMut(f64, JsValue)>::new(|id: f64, text: JsValue| told(id as i64, text.as_string()));
            let made = js_sys::Function::new_with_args("tell", SOCKETS_JS).call1(&JsValue::NULL, tell.as_ref()).ok();
            tell.forget();
            made
        };
    }

    /// Run the program's function, as a timer's is.
    fn run(f: &V, args: Vec<V>) {
        if let Err(e) = finish(crate::value::call(f, args)) {
            report(e);
        }
    }

    /// The page heard a message, or that the socket closed.
    fn told(id: i64, text: Option<String>) {
        // (Not borrowed while the program's function runs: it may use sockets.)
        let (f, args) = SOCKETS.with(|s| {
            let mut s = s.borrow_mut();
            let Some(p) = s.get_mut(&id) else { return (None, vec![]) };
            match text {
                Some(t) => match &p.on_message {
                    Some(f) => (Some(f.clone()), vec![V::Str(t.as_str().into())]),
                    None => {
                        p.early.push(t);
                        (None, vec![])
                    }
                },
                None => {
                    p.closed = true;
                    (p.on_close.take(), vec![])
                }
            }
        });
        if let Some(f) = f {
            run(&f, args);
        }
    }

    fn ask(name: &str, args: &[JsValue]) -> JsValue {
        PAGE.with(|p| {
            let Some(p) = p else { return JsValue::UNDEFINED };
            let f = js_sys::Reflect::get(p, &name.into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok());
            let list: js_sys::Array = args.iter().collect();
            f.and_then(|f| f.apply(p, &list).ok()).unwrap_or(JsValue::UNDEFINED)
        })
    }

    pub fn call(name: &str, a: &[V]) -> Option<R> {
        let id = match a.first() {
            Some(V::Int(n)) => *n,
            _ => 0,
        };
        let js = JsValue::from_f64(id as f64);
        Some(Ok(match name {
            "available" | "later" => V::Bool(true),
            "open" => {
                let id = SOCKETS.with(|s| {
                    let mut s = s.borrow_mut();
                    let id = s.len() as i64 + 1;
                    s.insert(id, Socket::default());
                    id
                });
                ask("open", &[JsValue::from_f64(id as f64), JsValue::from_str(&show(a.first().unwrap_or(&V::Nil)))]);
                V::Int(id)
            }
            "listen" => {
                let given = |i: usize| a.get(i).filter(|f| !matches!(f, V::Nil)).cloned();
                let early = SOCKETS.with(|s| {
                    s.borrow_mut().get_mut(&id).map(|p| {
                        p.on_message = given(1);
                        p.on_close = given(2);
                        std::mem::take(&mut p.early)
                    })
                });
                if let Some(f) = given(1) {
                    for t in early.unwrap_or_default() {
                        run(&f, vec![V::Str(t.as_str().into())]);
                    }
                }
                let closed = SOCKETS.with(|s| s.borrow_mut().get_mut(&id).and_then(|p| if p.closed || ask("state", &[js.clone()]).as_string().as_deref() == Some("closed") { p.on_close.take() } else { None }));
                if let Some(f) = closed {
                    run(&f, vec![]);
                }
                V::Nil
            }
            "send" => {
                let data = match a.get(1) {
                    Some(V::List(l)) => {
                        let bytes: Vec<u8> = l.borrow().iter().map(|b| if let V::Int(n) = b { *n as u8 } else { 0 }).collect();
                        js_sys::Uint8Array::from(&bytes[..]).into()
                    }
                    other => JsValue::from_str(&show(other.unwrap_or(&V::Nil))),
                };
                V::Bool(ask("send", &[js, data]).as_bool().unwrap_or(false))
            }
            "state" => V::Str(ask("state", &[js]).as_string().unwrap_or_else(|| "closed".into()).as_str().into()),
            "close" => {
                ask("close", &[js]);
                V::Nil
            }
            _ => return None,
        }))
    }
}
