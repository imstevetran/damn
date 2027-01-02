//! JPEG pictures, baseline and progressive, as RGBA: the reader of the
//! `image` module (core/src/std/image.dn), here for a game's own pictures,
//! which are read before any Damn code runs. Turned upright as their EXIF
//! orientation says. Lossless and arithmetic-coded ones (rare) aren't read.

const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55,
    62, 63,
];

/// A Huffman table: for each code length, its last code (-1: none), and
/// what to add to a code to find its symbol.
#[derive(Clone, Default)]
struct Huff {
    last: [i32; 17],
    shift: [i32; 17],
    values: Vec<u8>,
}

impl Huff {
    fn new(counts: &[u8], values: &[u8]) -> Huff {
        let mut h = Huff { last: [-1; 17], shift: [0; 17], values: values.to_vec() };
        let (mut code, mut k) = (0i32, 0i32);
        for len in 1..17 {
            let n = counts[len - 1] as i32;
            h.shift[len] = k - code;
            code += n;
            k += n;
            h.last[len] = if n > 0 { code - 1 } else { -1 };
            code *= 2;
        }
        h
    }
}

/// The bits of a scan, without its stuffed zeros; zeros after a marker.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    byte: u8,
    left: u32,
    ended: bool,
    /// How many more blocks of a progressive scan hold nothing new.
    empty: i32,
}

impl Bits<'_> {
    fn bit(&mut self) -> i32 {
        if self.left == 0 {
            self.byte = 0;
            if !self.ended {
                match (self.data.get(self.at), self.data.get(self.at + 1)) {
                    (Some(255), Some(0)) => {
                        self.byte = 255;
                        self.at += 2;
                    }
                    (Some(255), _) | (None, _) => self.ended = true,
                    (Some(&b), _) => {
                        self.byte = b;
                        self.at += 1;
                    }
                }
            }
            self.left = 8;
        }
        self.left -= 1;
        (self.byte >> self.left & 1) as i32
    }

    fn get(&mut self, n: u32) -> i32 {
        (0..n.min(16)).fold(0, |v, _| v * 2 + self.bit())
    }

    /// A coefficient of `t` bits, with its sign.
    fn signed(&mut self, t: u32) -> i32 {
        let t = t.min(16);
        let v = self.get(t);
        if t > 0 && v < 1 << (t - 1) {
            v - (1 << t) + 1
        } else {
            v
        }
    }

    /// The next symbol (0 when the bits aren't a code).
    fn symbol(&mut self, h: &Huff) -> u8 {
        let mut code = 0;
        for len in 1..17 {
            code = code * 2 + self.bit();
            if code <= h.last[len] {
                return h.values.get((code + h.shift[len]) as usize).copied().unwrap_or(0);
            }
        }
        0
    }

    /// On past the next restart marker.
    fn restart(&mut self) {
        (self.left, self.ended, self.empty) = (0, false, 0);
        while self.at + 1 < self.data.len() && !(self.data[self.at] == 255 && (208..=215).contains(&self.data[self.at + 1])) {
            self.at += 1;
        }
        self.at += 2;
    }
}

/// One colour component: its sampling, tables and coefficients.
struct Part {
    id: u8,
    h: usize,
    v: usize,
    table: usize,
    /// Its blocks across and down.
    across: usize,
    down: usize,
    coefs: Vec<i16>,
    pred: i32,
    dc: usize,
    ac: usize,
}

/// What a scan codes: coefficients `from` to `to`, and their bits (`high`:
/// already known above this one; `low`: this scan's lowest).
struct Scan {
    from: usize,
    to: usize,
    high: u32,
    low: u32,
    progressive: bool,
}

fn block(r: &mut Bits, p: &mut Part, base: usize, s: &Scan, dcs: &[Huff], acs: &[Huff]) {
    let Some(c) = p.coefs.get_mut(base..base + 64) else { return };
    let ac = &acs[p.ac];
    if s.from == 0 {
        if s.high == 0 {
            let t = r.symbol(&dcs[p.dc]) as u32;
            p.pred = p.pred.wrapping_add(r.signed(t));
            c[0] = p.pred.wrapping_shl(s.low) as i16;
        } else if r.bit() == 1 {
            c[0] |= 1 << s.low;
        }
        if s.progressive {
            return;
        }
    }
    let mut k = s.from.max(1);
    if s.high == 0 {
        if r.empty > 0 {
            r.empty -= 1;
            return;
        }
        while k <= s.to {
            let rs = r.symbol(ac);
            let (run, size) = ((rs >> 4) as u32, (rs & 15) as u32);
            if size == 0 {
                if run < 15 {
                    if s.progressive {
                        r.empty = (1 << run) - 1 + r.get(run);
                    }
                    return;
                }
                k += 16;
                continue;
            }
            k += run as usize;
            if k > 63 {
                return;
            }
            c[ZIGZAG[k] as usize] = r.signed(size).wrapping_shl(s.low) as i16;
            k += 1;
        }
        return;
    }
    // A refining scan: a bit for each coefficient already there, and new
    // ones of one unit.
    let one = 1i16 << s.low;
    let refine = |r: &mut Bits, c: &mut i16| {
        if r.bit() == 1 && c.unsigned_abs() & one as u16 == 0 {
            *c = if *c >= 0 { c.wrapping_add(one) } else { c.wrapping_sub(one) };
        }
    };
    if r.empty == 0 {
        while k <= s.to {
            let rs = r.symbol(ac);
            let (mut run, size) = ((rs >> 4) as u32, rs & 15);
            let mut new = 0;
            if size != 0 {
                new = if r.bit() == 1 { one } else { -one };
            } else if run != 15 {
                r.empty = (1 << run) + r.get(run);
                break;
            }
            while k <= s.to {
                let at = &mut c[ZIGZAG[k] as usize];
                k += 1;
                if *at != 0 {
                    refine(r, at);
                } else if run == 0 {
                    *at = new;
                    break;
                } else {
                    run -= 1;
                }
            }
        }
    }
    if r.empty > 0 {
        while k <= s.to {
            let at = &mut c[ZIGZAG[k] as usize];
            if *at != 0 {
                refine(r, at);
            }
            k += 1;
        }
        r.empty -= 1;
    }
}

/// A part's samples, `across * 8` wide.
fn samples(p: &Part, q: &[u16; 64], cos: &[[f32; 8]; 8]) -> Vec<u8> {
    let wide = p.across * 8;
    let mut out = vec![0u8; wide * p.down * 8];
    for (i, c) in p.coefs.chunks_exact(64).enumerate() {
        let start = (i / p.across) * 8 * wide + (i % p.across) * 8;
        if c[1..].iter().all(|&v| v == 0) {
            // Only its average: one colour.
            let v = (c[0] as f32 * q[0] as f32 / 8.0 + 128.0).round() as u8;
            for y in 0..8 {
                out[start + y * wide..start + y * wide + 8].fill(v);
            }
            continue;
        }
        // Down each column that has anything, then along the rows.
        let mut t = [[0f32; 8]; 8];
        let mut used = [false; 8];
        for (k, &v) in c.iter().enumerate().filter(|(_, v)| **v != 0) {
            let f = v as f32 * q[k] as f32;
            used[k % 8] = true;
            for y in 0..8 {
                t[y][k % 8] += f * cos[y][k / 8];
            }
        }
        for y in 0..8 {
            for x in 0..8 {
                let sum: f32 = (0..8).filter(|&u| used[u]).map(|u| t[y][u] * cos[x][u]).sum();
                out[start + y * wide + x] = (sum + 128.0).round() as u8;
            }
        }
    }
    out
}

/// The orientation (1 to 8) an Exif segment gives; 1 when it gives none.
fn orientation(b: &[u8]) -> u16 {
    let read = || {
        let t = b.strip_prefix(b"Exif\0\0")?;
        let little = *t.first()? == b'I';
        let two = |at: usize| {
            let p = [*t.get(at)?, *t.get(at + 1)?];
            Some(if little { u16::from_le_bytes(p) } else { u16::from_be_bytes(p) })
        };
        let (a, c) = (two(4)? as usize, two(6)? as usize);
        let at = if little { a + (c << 16) } else { (a << 16) + c };
        let entry = (0..two(at)? as usize).map(|i| at + 2 + i * 12).find(|&e| two(e) == Some(274))?;
        two(entry + 8).filter(|v| (1..=8).contains(v))
    };
    read().unwrap_or(1)
}

pub(crate) fn is_jpeg(b: &[u8]) -> bool {
    b.starts_with(&[0xff, 0xd8, 0xff])
}

/// A JPEG file's width, height and RGBA pixels.
pub(crate) fn decode(b: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let cut = || "the JPEG is cut short".to_string();
    let two = |s: &[u8], at: usize| Some(u16::from_be_bytes([*s.get(at)?, *s.get(at + 1)?]) as usize);
    let mut quant = [[0u16; 64]; 4];
    let mut dcs = vec![Huff::new(&[0; 16], &[]); 4];
    let mut acs = dcs.clone();
    let mut parts: Vec<Part> = Vec::new();
    let (mut w, mut h, mut hmax, mut vmax, mut mcus) = (0, 0, 1, 1, (0, 0));
    let (mut progressive, mut interval, mut turn, mut adobe) = (false, 0, 1, None);
    let mut at = 2;
    while at + 4 <= b.len() {
        let m = b[at + 1];
        if b[at] != 255 || m == 255 {
            at += 1;
            continue;
        }
        if m <= 1 || (208..=216).contains(&m) {
            at += 2;
            continue;
        }
        if m == 217 {
            break;
        }
        let end = at + 2 + two(b, at + 2).ok_or_else(cut)?;
        let Some(s) = b.get(at + 4..end) else { break };
        at = end;
        match m {
            219 => {
                let mut p = 0;
                while p < s.len() {
                    let (wide, id) = (s[p] >> 4 == 1, (s[p] & 3) as usize);
                    p += 1;
                    for &z in &ZIGZAG {
                        quant[id][z as usize] = if wide { two(s, p) } else { s.get(p).map(|&v| v as usize) }.ok_or_else(cut)? as u16;
                        p += 1 + wide as usize;
                    }
                }
            }
            196 => {
                let mut p = 0;
                while p + 17 <= s.len() {
                    let counts = &s[p + 1..p + 17];
                    let n: usize = counts.iter().map(|&c| c as usize).sum();
                    let values = s.get(p + 17..p + 17 + n).ok_or_else(cut)?;
                    let tables = if s[p] >> 4 == 0 { &mut dcs } else { &mut acs };
                    tables[(s[p] & 3) as usize] = Huff::new(counts, values);
                    p += 17 + n;
                }
            }
            192..=194 => {
                progressive = m == 194;
                (h, w) = (two(s, 1).ok_or_else(cut)?, two(s, 3).ok_or_else(cut)?);
                if s[0] != 8 || w == 0 || h == 0 || w * h > 100_000_000 || !parts.is_empty() {
                    return Err("this kind of JPEG can't be read".into());
                }
                let n = *s.get(5).ok_or_else(cut)? as usize;
                for c in s.get(6..6 + n * 3).ok_or_else(cut)?.chunks_exact(3) {
                    let (ph, pv) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&ph) || !(1..=4).contains(&pv) {
                        return Err("this kind of JPEG can't be read".into());
                    }
                    (hmax, vmax) = (ph.max(hmax), pv.max(vmax));
                    parts.push(Part { id: c[0], h: ph, v: pv, table: (c[2] & 3) as usize, across: 0, down: 0, coefs: Vec::new(), pred: 0, dc: 0, ac: 0 });
                }
                mcus = (w.div_ceil(8 * hmax), h.div_ceil(8 * vmax));
                for p in &mut parts {
                    (p.across, p.down) = (mcus.0 * p.h, mcus.1 * p.v);
                    p.coefs = vec![0; p.across * p.down * 64];
                }
            }
            195 | 197..=199 | 201..=203 | 205..=207 => return Err("this kind of JPEG can't be read".into()),
            221 => interval = two(s, 0).ok_or_else(cut)?,
            225 if s.starts_with(b"Exif") => turn = orientation(s),
            238 if s.starts_with(b"Adobe") => adobe = s.get(11).copied(),
            218 => {
                let n = *s.first().ok_or_else(cut)? as usize;
                let (names, last) = (s.get(1..1 + n * 2).ok_or_else(cut)?, s.get(1 + n * 2..4 + n * 2).ok_or_else(cut)?);
                let mut scan: Vec<usize> = Vec::new();
                for c in names.chunks_exact(2) {
                    if let Some(i) = parts.iter().position(|p| p.id == c[0]) {
                        (parts[i].dc, parts[i].ac, parts[i].pred) = ((c[1] >> 4 & 3) as usize, (c[1] & 3) as usize, 0);
                        scan.push(i);
                    }
                }
                let how = match progressive {
                    true => Scan { from: last[0] as usize, to: (last[1] as usize).min(63), high: (last[2] >> 4) as u32, low: (last[2] & 15).min(13) as u32, progressive },
                    false => Scan { from: 0, to: 63, high: 0, low: 0, progressive },
                };
                let mut r = Bits { data: b, at, byte: 0, left: 0, ended: false, empty: 0 };
                // One component: as many of its blocks as cover the picture,
                // in rows. Several: each square of the picture, part by part.
                let (many, one) = match scan[..] {
                    [] => (0, None),
                    [i] => {
                        let p = &parts[i];
                        let (x, y) = ((w * p.h).div_ceil(hmax).div_ceil(8), (h * p.v).div_ceil(vmax).div_ceil(8));
                        (x * y, Some(x))
                    }
                    _ => (mcus.0 * mcus.1, None),
                };
                for i in 0..many {
                    if interval > 0 && i > 0 && i % interval == 0 {
                        r.restart();
                        scan.iter().for_each(|&i| parts[i].pred = 0);
                    }
                    if let Some(across) = one {
                        let p = &mut parts[scan[0]];
                        let base = (i / across * p.across + i % across) * 64;
                        block(&mut r, p, base, &how, &dcs, &acs);
                        continue;
                    }
                    for &j in &scan {
                        let p = &mut parts[j];
                        for v in 0..p.v {
                            for u in 0..p.h {
                                let base = ((i / mcus.0 * p.v + v) * p.across + i % mcus.0 * p.h + u) * 64;
                                block(&mut r, p, base, &how, &dcs, &acs);
                            }
                        }
                    }
                }
                at = r.at;
            }
            _ => {}
        }
    }
    if parts.is_empty() {
        return Err(cut());
    }
    let mut cos = [[0f32; 8]; 8];
    for (x, row) in cos.iter_mut().enumerate() {
        for (u, c) in row.iter_mut().enumerate() {
            let size = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            *c = (((2 * x + 1) * u) as f64 * std::f64::consts::PI / 16.0).cos() as f32 * size as f32 / 2.0;
        }
    }
    let planes: Vec<Vec<u8>> = parts.iter().map(|p| samples(p, &quant[p.table], &cos)).collect();
    let mut out = Vec::with_capacity(w * h * 4);
    let whole = |v: f32| v.round() as u8;
    let rgb = |y: u8, cb: u8, cr: u8| {
        let (y, cb, cr) = (y as f32, cb as f32 - 128.0, cr as f32 - 128.0);
        [whole(y + 1.402 * cr), whole(y - 0.344136 * cb - 0.714136 * cr), whole(y + 1.772 * cb)]
    };
    for y in 0..h {
        let rows: Vec<&[u8]> = parts.iter().zip(&planes).map(|(p, s)| &s[y * p.v / vmax * p.across * 8..][..p.across * 8]).collect();
        for x in 0..w {
            let c = |i: usize| rows[i][x * parts[i].h / hmax];
            let [r, g, b] = match parts.len() {
                1 | 2 => [c(0); 3],
                3 if adobe == Some(0) => [c(0), c(1), c(2)],
                3 => rgb(c(0), c(1), c(2)),
                // Adobe's CMYK (stored the other way round), or YCCK.
                _ => {
                    let cmy = if adobe == Some(2) { rgb(c(0), c(1), c(2)).map(|v| 255 - v) } else { [c(0), c(1), c(2)] };
                    cmy.map(|v| (v as u32 * c(3) as u32 / 255) as u8)
                }
            };
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Ok(upright(w, h, out, turn))
}

/// The pixels turned as an EXIF orientation says.
fn upright(w: usize, h: usize, px: Vec<u8>, turn: u16) -> (u32, u32, Vec<u8>) {
    if turn == 1 {
        return (w as u32, h as u32, px);
    }
    let (ow, oh) = if turn >= 5 { (h, w) } else { (w, h) };
    let mut out = Vec::with_capacity(px.len());
    for y in 0..oh {
        for x in 0..ow {
            let (sx, sy) = match turn {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            out.extend_from_slice(&px[(sy * w + sx) * 4..][..4]);
        }
    }
    (ow as u32, oh as u32, out)
}
