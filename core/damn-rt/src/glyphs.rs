//! Text drawn with the computer's own fonts, for the `image` module: Core
//! Text on a Mac, an iPhone or an iPad (its fonts, their weights, and the
//! fonts it goes to for emoji and other scripts). Elsewhere there's none, and
//! `image` writes with the small font it carries.

use crate::value::*;

/// How some text is to look.
pub struct Style<'a> {
    /// A family ("Avenir Next"), a font's own name, a font file, or "" for the system's.
    pub font: &'a str,
    pub size: f64,
    /// 100 to 900.
    pub weight: f64,
    /// Red, green, blue, alpha, each 0 to 1.
    pub color: [f64; 4],
    /// Where lines are broken; 0 for only at "\n".
    pub width: f64,
    /// 0 left, 1 right, 2 centre.
    pub align: u8,
}

/// Drawn text: `rgba` is `w` by `h` pixels, and goes `pad` pixels left of and
/// above where the text starts (letters may lean out of their box).
pub struct Drawn {
    pub w: usize,
    pub h: usize,
    pub pad: usize,
    pub rgba: Vec<u8>,
}

/// `glyphs.measure(words, style)`: [width, height] in pixels.
/// `glyphs.draw(words, style)`: {w, h, pad, data}, data as an image's.
/// nil where there are no fonts to draw with.
pub fn call(name: &str, a: &[V]) -> Option<R> {
    let words = show(&arg(a, 0));
    let style = arg(a, 1);
    let field = |f: &str| get_field_r(&style, f).unwrap_or(V::Nil);
    let number = |f: &str, or: f64| match field(f) {
        V::Int(n) => n as f64,
        V::Float(n) => n,
        _ => or,
    };
    let mut color = [1.0; 4];
    if let V::List(l) = field("color") {
        for (i, c) in color.iter_mut().enumerate() {
            if let Some(V::Int(n)) = l.get(i) {
                *c = n as f64 / 255.0;
            }
        }
    }
    let font = show(&field("font"));
    let how = Style {
        font: &font,
        size: number("size", 16.0).clamp(1.0, 2000.0),
        weight: number("weight", 400.0),
        color,
        width: number("width", 0.0),
        align: number("align", 0.0) as u8,
    };
    Some(Ok(match name {
        "measure" => measure(&words, &how).map_or(V::Nil, |(w, h)| list(vec![V::Float(w), V::Float(h)])),
        "draw" => draw(&words, &how).map_or(V::Nil, |d| {
            rec(vec![
                ("w", V::Int(d.w as i64)),
                ("h", V::Int(d.h as i64)),
                ("pad", V::Int(d.pad as i64)),
                ("data", byte_list(&d.rgba)),
            ])
        }),
        _ => return None,
    }))
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use apple::{draw, measure};

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub fn measure(_: &str, _: &Style) -> Option<(f64, f64)> {
    None
}
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub fn draw(_: &str, _: &Style) -> Option<Drawn> {
    None
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple {
    use super::{Drawn, Style};
    use std::ffi::c_void;
    use std::ptr::null;

    type Ref = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Range {
        at: isize,
        len: isize,
    }
    #[repr(C)]
    struct Setting {
        spec: u32,
        size: usize,
        value: Ref,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFRelease(x: Ref);
        fn CFStringCreateWithBytes(a: Ref, bytes: *const u8, len: isize, encoding: u32, external: u8) -> Ref;
        fn CFStringCompare(a: Ref, b: Ref, how: usize) -> isize;
        fn CFNumberCreate(a: Ref, kind: isize, value: Ref) -> Ref;
        fn CFDictionaryCreate(a: Ref, keys: *const Ref, values: *const Ref, n: isize, k: Ref, v: Ref) -> Ref;
        fn CFAttributedStringCreate(a: Ref, text: Ref, attributes: Ref) -> Ref;
        fn CFURLCreateFromFileSystemRepresentation(a: Ref, path: *const u8, len: isize, folder: u8) -> Ref;
        fn CFArrayGetCount(a: Ref) -> isize;
        fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
    }
    #[link(name = "CoreText", kind = "framework")]
    extern "C" {
        static kCTFontAttributeName: Ref;
        static kCTForegroundColorAttributeName: Ref;
        static kCTParagraphStyleAttributeName: Ref;
        static kCTFontFamilyNameAttribute: Ref;
        static kCTFontTraitsAttribute: Ref;
        static kCTFontWeightTrait: Ref;
        fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: Ref) -> Ref;
        fn CTFontCreateWithName(name: Ref, size: f64, matrix: Ref) -> Ref;
        fn CTFontCreateWithFontDescriptor(d: Ref, size: f64, matrix: Ref) -> Ref;
        fn CTFontCopyFontDescriptor(f: Ref) -> Ref;
        fn CTFontCopyFamilyName(f: Ref) -> Ref;
        fn CTFontCopyPostScriptName(f: Ref) -> Ref;
        fn CTFontCopyFullName(f: Ref) -> Ref;
        fn CTFontDescriptorCreateWithAttributes(a: Ref) -> Ref;
        fn CTFontDescriptorCreateCopyWithAttributes(d: Ref, a: Ref) -> Ref;
        fn CTFontManagerCreateFontDescriptorsFromURL(url: Ref) -> Ref;
        fn CTParagraphStyleCreate(settings: *const Setting, n: usize) -> Ref;
        fn CTFramesetterCreateWithAttributedString(s: Ref) -> Ref;
        fn CTFramesetterSuggestFrameSizeWithConstraints(f: Ref, r: Range, a: Ref, most: Size, fit: *mut Range) -> Size;
        fn CTFramesetterCreateFrame(f: Ref, r: Range, path: Ref, a: Ref) -> Ref;
        fn CTFrameDraw(f: Ref, context: Ref);
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        static kCGColorSpaceSRGB: Ref;
        fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
        fn CGColorCreate(space: Ref, parts: *const f64) -> Ref;
        fn CGPathCreateWithRect(r: Rect, m: Ref) -> Ref;
        fn CGBitmapContextCreate(data: *mut u8, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
        fn CGContextSetShouldSmoothFonts(c: Ref, on: bool);
    }

    /// Something to let go of when it's done with.
    struct Own(Ref);
    impl Own {
        fn new(r: Ref) -> Option<Own> {
            (!r.is_null()).then_some(Own(r))
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    fn text(s: &str) -> Option<Own> {
        Own::new(unsafe { CFStringCreateWithBytes(null(), s.as_ptr(), s.len() as isize, 0x0800_0100, 0) })
    }

    fn map(pairs: &[(Ref, Ref)]) -> Option<Own> {
        let (k, v): (Vec<Ref>, Vec<Ref>) = pairs.iter().copied().unzip();
        Own::new(unsafe {
            CFDictionaryCreate(
                null(),
                k.as_ptr(),
                v.as_ptr(),
                k.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            )
        })
    }

    /// CSS's weight (100 to 900) as Core Text's (-1 to 1).
    fn weight(w: f64) -> f64 {
        const STEPS: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];
        let at = (w / 100.0 - 1.0).clamp(0.0, 8.0);
        let i = (at as usize).min(7);
        STEPS[i] + (STEPS[i + 1] - STEPS[i]) * (at - i as f64)
    }

    fn font(s: &Style) -> Option<Own> {
        unsafe {
            let w = weight(s.weight);
            let number = Own::new(CFNumberCreate(null(), 13, &w as *const f64 as Ref))?;
            let traits = map(&[(kCTFontWeightTrait, number.0)])?;
            if !s.font.is_empty() {
                let end = s.font.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                if matches!(end.as_str(), "ttf" | "otf" | "ttc") {
                    let url = Own::new(CFURLCreateFromFileSystemRepresentation(null(), s.font.as_ptr(), s.font.len() as isize, 0))?;
                    if let Some(all) = Own::new(CTFontManagerCreateFontDescriptorsFromURL(url.0)) {
                        if CFArrayGetCount(all.0) > 0 {
                            return Own::new(CTFontCreateWithFontDescriptor(CFArrayGetValueAtIndex(all.0, 0), s.size, null()));
                        }
                    }
                }
                let name = text(s.font)?;
                let same = |got: Ref| Own::new(got).is_some_and(|g| CFStringCompare(g.0, name.0, 1) == 0);
                let wanted = map(&[(kCTFontFamilyNameAttribute, name.0), (kCTFontTraitsAttribute, traits.0)])?;
                let d = Own::new(CTFontDescriptorCreateWithAttributes(wanted.0))?;
                let f = Own::new(CTFontCreateWithFontDescriptor(d.0, s.size, null()))?;
                if same(CTFontCopyFamilyName(f.0)) {
                    return Some(f);
                }
                // One font's own name ("AvenirNext-Bold", "Avenir Next Bold").
                let f = Own::new(CTFontCreateWithName(name.0, s.size, null()))?;
                if same(CTFontCopyPostScriptName(f.0)) || same(CTFontCopyFullName(f.0)) {
                    return Some(f);
                }
            }
            // The system's: also for a font this computer doesn't have.
            let f = Own::new(CTFontCreateUIFontForLanguage(2, s.size, null()))?;
            let d = Own::new(CTFontCopyFontDescriptor(f.0))?;
            let more = map(&[(kCTFontTraitsAttribute, traits.0)])?;
            let d = Own::new(CTFontDescriptorCreateCopyWithAttributes(d.0, more.0))?;
            Own::new(CTFontCreateWithFontDescriptor(d.0, s.size, null()))
        }
    }

    const ALL: Range = Range { at: 0, len: 0 };

    /// The text ready to lay out, and the size it takes.
    fn set(words: &str, s: &Style) -> Option<(Own, Size)> {
        unsafe {
            let font = font(s)?;
            let space = Own::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
            let color = Own::new(CGColorCreate(space.0, s.color.as_ptr()))?;
            let align = s.align;
            let setting = Setting { spec: 0, size: 1, value: &align as *const u8 as Ref };
            let para = Own::new(CTParagraphStyleCreate(&setting, 1))?;
            let how = map(&[
                (kCTFontAttributeName, font.0),
                (kCTForegroundColorAttributeName, color.0),
                (kCTParagraphStyleAttributeName, para.0),
            ])?;
            let words = text(words)?;
            let styled = Own::new(CFAttributedStringCreate(null(), words.0, how.0))?;
            let setter = Own::new(CTFramesetterCreateWithAttributedString(styled.0))?;
            let most = Size { w: if s.width > 0.0 { s.width } else { 1e6 }, h: 1e6 };
            let size = CTFramesetterSuggestFrameSizeWithConstraints(setter.0, ALL, null(), most, std::ptr::null_mut());
            Some((setter, size))
        }
    }

    pub fn measure(words: &str, s: &Style) -> Option<(f64, f64)> {
        set(words, s).map(|(_, size)| (size.w, size.h))
    }

    pub fn draw(words: &str, s: &Style) -> Option<Drawn> {
        let (setter, size) = set(words, s)?;
        let pad = (s.size * 0.5).ceil();
        let across = if s.width > 0.0 { s.width } else { size.w.ceil() + 1.0 };
        let (w, h) = ((across + pad * 2.0).ceil() as usize, (size.h.ceil() + pad * 2.0) as usize);
        if w.checked_mul(h)? > 1 << 28 {
            return None;
        }
        let mut rgba = vec![0u8; w * h * 4];
        unsafe {
            let space = Own::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
            let page = Own::new(CGBitmapContextCreate(rgba.as_mut_ptr(), w, h, 8, w * 4, space.0, 1))?;
            CGContextSetShouldSmoothFonts(page.0, false);
            // Its bottom left is 0, 0; a frame fills from the top. (Two points
            // more than it takes, or a last line may be left out.)
            let r = Rect { x: pad, y: h as f64 - pad - size.h.ceil() - 2.0, w: across, h: size.h.ceil() + 2.0 };
            let path = Own::new(CGPathCreateWithRect(r, null()))?;
            let frame = Own::new(CTFramesetterCreateFrame(setter.0, ALL, path.0, null()))?;
            CTFrameDraw(frame.0, page.0);
        }
        // Core Graphics keeps colours already times their alpha.
        for p in rgba.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a > 0 && a < 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Some(Drawn { w, h, pad: pad as usize, rgba })
    }
}
