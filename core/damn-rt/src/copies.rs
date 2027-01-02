//! Models the graphics chip keeps: each part's corners go to it once, and a
//! `game.model` call adds only a copy (where it is, how it's turned and
//! sized, its colour and surface). Copies of the same part with the same
//! picture are drawn together, however many there are.
//!
//! What this can't draw the same way is drawn the long way, corner by
//! corner: a posed model, one that's see-through (by its colour, or by its
//! picture, which hides what's drawn after it), and every copy of a frame with decals
//! or with shadows worked out on the processor (another light's or a lamp's,
//! on a plane).

use super::*;

/// A corner on the GPU: its place, its place on the picture, its direction
/// (w 1: a flat face, lit from either side) and its tangent.
pub const MESH: usize = 13;
/// A copy on the GPU: its matrix (three rows), its colour, its own light
/// with its roughness, then its metalness, flags and relief.
pub const COPY: usize = 24;

/// A part's corners as the GPU keeps them, and the ball around them.
pub struct Mesh {
    pub corners: Vec<f32>,
    lo: V3,
    hi: V3,
}

/// Copies drawn together.
#[derive(Clone)]
pub struct Batch {
    pub mesh: usize,
    pub image: i32,
    pub normal: i32,
    pub viewport: [f32; 4],
    /// Whether they cast shadows.
    pub casts: bool,
    /// Its camera, in `Frame::cameras`.
    pub camera: usize,
    /// Its copies in `Frame::data`: where they start, how many the camera
    /// may see (they come first), and how many there are.
    pub start: u32,
    pub seen: u32,
    pub count: u32,
}

/// The frame's copies, ready for the GPU.
#[derive(Default)]
pub struct Frame {
    pub batches: Vec<Batch>,
    pub data: Vec<f32>,
    pub cameras: Vec<[f32; 16]>,
}

/// A batch while the frame is being drawn.
struct Open {
    mesh: usize,
    paint: Paint,
    viewport: [f32; 4],
    casts: bool,
    camera: usize,
    seen: Vec<f32>,
    unseen: Vec<f32>,
}

/// What tells two batches apart: part, picture, normal map, viewport, whether
/// they cast shadows, camera.
type Key = (usize, i32, i32, [u32; 4], bool, usize);

#[derive(Default)]
struct Copies {
    meshes: Vec<Mesh>,
    /// Each model's parts, as meshes.
    models: HashMap<String, std::rc::Rc<Vec<usize>>>,
    open: Vec<Open>,
    find: HashMap<Key, usize>,
    cameras: Vec<[f32; 16]>,
    /// The corners of a box around each copy, for the shadow maps to fit.
    boxes: Vec<V3>,
    /// Whether each picture (at a version) is solid all over.
    solid: HashMap<(usize, u32), bool>,
    frame: Frame,
}

thread_local! {
    static COPIES: RefCell<Copies> = RefCell::new(Copies::default());
    /// ELYSIUM_NO_COPIES=1 draws every model the long way (to compare).
    static OFF: bool = crate::setting_os("ELYSIUM_NO_COPIES").is_some();
}

/// A part's triangles as a mesh, in the model's own space.
fn mesh_of(tris: &[Tri]) -> Mesh {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut corners = Vec::with_capacity(tris.len() * 3 * MESH);
    for tri in tris {
        let t = &tri.p;
        let flat = norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
        let tangent = tangent(tri, flat);
        for k in 0..3 {
            for a in 0..3 {
                lo[a] = lo[a].min(t[k][a]);
                hi[a] = hi[a].max(t[k][a]);
            }
            let (n, side) = tri.n.map_or((flat, 1.0), |ns| (ns[k], 0.0));
            corners.extend_from_slice(&t[k]);
            corners.extend_from_slice(&tri.uv[k]);
            corners.extend_from_slice(&n);
            corners.push(side);
            corners.extend_from_slice(&tangent);
        }
    }
    Mesh { corners, lo, hi }
}

/// Whether picture `id` is solid all over (none is). One whose pixels
/// aren't here (a browser's video) isn't known to be.
fn solid(c: &mut Copies, id: i32) -> bool {
    if id < 0 {
        return true;
    }
    STATE.with(|s| {
        let s = s.borrow();
        let Some(image) = s.images.get(id as usize) else { return false };
        *c.solid.entry((id as usize, image.version)).or_insert_with(|| !image.rgba.is_empty() && image.rgba.chunks_exact(4).all(|p| p[3] == 255))
    })
}

/// `game.model` as copies; false when it has to be drawn the long way.
pub(super) fn model(a: &[V]) -> Result<bool, Ctl> {
    let Some(V::Str(name)) = a.first() else { return Ok(false) };
    let name: &str = name;
    let (scale, spin) = (n(a, 4, 1.0), n(a, 5, 0.0));
    // (A model of no size, or turned inside out by its size.)
    if OFF.with(|o| *o) || !(scale > 0.0) || SCENE.with(|s| s.borrow().poses.contains_key(name)) {
        return Ok(false);
    }
    let Some(loaded) = model_named(name) else { return Ok(false) };
    let given = match a.get(6) {
        None | Some(V::Nil) => None,
        Some(_) => Some(paint(a, 6)?),
    };
    let mut paints = Vec::with_capacity(loaded.rest.len());
    for part in &loaded.rest {
        let p = match given {
            Some(g) => g,
            None => part_paint(part)?,
        };
        if p.c[3] < 0.999 || p.lamps_done || !COPIES.with(|c| solid(&mut c.borrow_mut(), p.image)) {
            return Ok(false);
        }
        paints.push(p);
    }
    let (sn, cs) = spin.sin_cos();
    let at: Xform = [cs * scale, 0.0, sn * scale, n(a, 1, 0.0), 0.0, scale, 0.0, n(a, 2, 0.0), -sn * scale, 0.0, cs * scale, n(a, 3, 0.0)];
    let m = XFORM.with(|x| then(&x.borrow().0, &at));
    if m.iter().any(|v| !v.is_finite()) {
        return Ok(false);
    }
    let camera = camera_cols();
    let viewport = STATE.with(|s| s.borrow().viewport);
    let casts = SCENE.with(|s| s.borrow().shadows);
    COPIES.with(|c| {
        let c = &mut *c.borrow_mut();
        let parts = match c.models.get(name) {
            Some(p) => p.clone(),
            None => {
                let first = c.meshes.len();
                c.meshes.extend(loaded.rest.iter().map(|p| mesh_of(&p.tris)));
                let parts = std::rc::Rc::new((first..c.meshes.len()).collect::<Vec<_>>());
                c.models.insert(name.to_string(), parts.clone());
                parts
            }
        };
        if c.cameras.last() != Some(&camera) {
            c.cameras.push(camera);
        }
        for (&mesh, &p) in parts.iter().zip(&paints) {
            c.add(mesh, p, &m, viewport, casts);
        }
    });
    Ok(true)
}

impl Copies {
    fn add(&mut self, mesh: usize, p: Paint, m: &Xform, viewport: [f32; 4], casts: bool) {
        let (lo, hi) = (self.meshes[mesh].lo, self.meshes[mesh].hi);
        if lo[0] > hi[0] {
            return; // (no triangles)
        }
        let camera = self.cameras.len() - 1;
        let key = (mesh, p.image, p.normal, viewport.map(f32::to_bits), casts, camera);
        let open = &mut self.open;
        let k = *self.find.entry(key).or_insert_with(|| {
            open.push(Open { mesh, paint: p, viewport, casts, camera, seen: Vec::new(), unseen: Vec::new() });
            open.len() - 1
        });
        let ends: [V3; 8] = std::array::from_fn(|i| {
            let p = [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
            [0, 1, 2].map(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3])
        });
        if casts {
            self.boxes.extend_from_slice(&ends);
        }
        let to = if in_sight(&self.cameras[camera], &ends) { &mut self.open[k].seen } else { &mut self.open[k].unseen };
        let flags = if p.normal >= 0 { BUMPY } else { 0.0 } + if p.unlit { UNLIT } else { 0.0 };
        to.extend_from_slice(m);
        to.extend_from_slice(&p.c);
        to.extend_from_slice(&[p.emissive[0], p.emissive[1], p.emissive[2], p.roughness, p.metalness, flags, p.relief.max(1e-3), 0.0]);
    }
}

/// Whether a box (its eight corners) may be in the camera's sight: not when
/// all of it is past one of the picture's edges, or behind the eye.
fn in_sight(m: &[f32; 16], ends: &[V3; 8]) -> bool {
    let clip = ends.map(|p| [0, 1, 2, 3].map(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]));
    let past = |f: fn(&[f32; 4]) -> bool| clip.iter().all(f);
    !(past(|c| c[0] < -c[3]) || past(|c| c[0] > c[3]) || past(|c| c[1] < -c[3]) || past(|c| c[1] > c[3]) || past(|c| c[2] < 0.0) || past(|c| c[2] > c[3]))
}

/// Forget the frame's copies (a new frame, or a clear).
pub fn forget() {
    COPIES.with(|c| {
        let mut c = c.borrow_mut();
        c.open.clear();
        c.find.clear();
        c.cameras.clear();
        c.boxes.clear();
        c.frame = Frame::default();
    });
}

/// Shadows were turned off: what's drawn so far casts none.
pub(super) fn no_shadows() {
    COPIES.with(|c| {
        let mut c = c.borrow_mut();
        c.boxes.clear();
        c.find.clear();
        c.open.iter_mut().for_each(|o| o.casts = false);
    });
}

/// The boxes around the frame's copies, for the shadow maps to fit.
pub(super) fn boxes() -> Vec<V3> {
    COPIES.with(|c| c.borrow().boxes.clone())
}

/// The frame is drawn: its copies as the GPU takes them, those the camera
/// may see first. `long`: as triangles instead, for what only those have.
pub(super) fn finish(long: bool) {
    COPIES.with(|c| {
        let c = &mut *c.borrow_mut();
        let open = std::mem::take(&mut c.open);
        c.find.clear();
        let cameras = std::mem::take(&mut c.cameras);
        if long {
            c.boxes.clear();
            for o in &open {
                for data in o.seen.chunks_exact(COPY).chain(o.unseen.chunks_exact(COPY)) {
                    draw_long(&c.meshes[o.mesh], o, data, cameras[o.camera]);
                }
            }
            return;
        }
        let mut f = Frame { cameras, ..Frame::default() };
        for o in open {
            f.batches.push(Batch {
                mesh: o.mesh,
                image: o.paint.image,
                normal: o.paint.normal,
                viewport: o.viewport,
                casts: o.casts,
                camera: o.camera,
                start: (f.data.len() / COPY) as u32,
                seen: (o.seen.len() / COPY) as u32,
                count: ((o.seen.len() + o.unseen.len()) / COPY) as u32,
            });
            f.data.extend_from_slice(&o.seen);
            f.data.extend_from_slice(&o.unseen);
        }
        c.frame = f;
    });
}

/// One copy as triangles, as the long way draws them.
fn draw_long(mesh: &Mesh, o: &Open, data: &[f32], camera: [f32; 16]) {
    let m: Xform = data[..12].try_into().unwrap();
    let paint = Paint {
        c: data[12..16].try_into().unwrap(),
        emissive: data[16..19].try_into().unwrap(),
        roughness: data[19],
        metalness: data[20],
        unlit: data[21] >= UNLIT,
        relief: data[22],
        ..o.paint
    };
    let before = XFORM.with(|x| std::mem::replace(&mut x.borrow_mut().0, m));
    let tris: Vec<Tri> = mesh
        .corners
        .chunks_exact(3 * MESH)
        .map(|t| {
            let of = |k: usize, at: usize| -> V3 { t[k * MESH + at..k * MESH + at + 3].try_into().unwrap() };
            placed(&Tri {
                p: [of(0, 0), of(1, 0), of(2, 0)],
                uv: [0, 1, 2].map(|k| [t[k * MESH + 3], t[k * MESH + 4]]),
                n: (t[8] == 0.0).then(|| [of(0, 5), of(1, 5), of(2, 5)]),
            })
        })
        .collect();
    XFORM.with(|x| x.borrow_mut().0 = before);
    if o.casts {
        cast(&tris);
    }
    let mut out = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let now = std::mem::replace(&mut s.viewport, o.viewport);
        s.using3(paint.image, paint.normal, camera);
        s.viewport = now;
        std::mem::take(&mut s.verts3)
    });
    lit_corners(&tris, paint, None, None, false, &mut out);
    STATE.with(|s| s.borrow_mut().verts3 = out);
}

/// The finished frame's copies.
pub fn with_frame<T>(f: impl FnOnce(&Frame) -> T) -> T {
    COPIES.with(|c| f(&c.borrow().frame))
}

/// The meshes from number `from` on (the GPU keeps those before it).
pub fn new_meshes(from: usize, mut f: impl FnMut(&Mesh)) {
    COPIES.with(|c| c.borrow().meshes.iter().skip(from).for_each(&mut f));
}
