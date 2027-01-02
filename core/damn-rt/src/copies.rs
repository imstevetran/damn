//! Models the graphics chip keeps: each part's corners go to it once, and a
//! `game.model` call adds only a copy (where it is, how it's turned and
//! sized, its colour and surface). Copies of the same part with the same
//! picture are drawn together, however many there are.
//!
//! A posed model (`game.pose`) is the same: its corners stay on the chip as
//! they are before any pose, and a frame brings only the bones' matrices,
//! once for all the copies at the same moment of the same animation.
//!
//! What this can't draw the same way is drawn the long way, corner by
//! corner: a model whose shape changes by morph targets, one that's see-through (by its colour, or by its
//! picture, which hides what's drawn after it), and every copy of a frame with decals
//! or with shadows worked out on the processor (another light's or a lamp's,
//! on a plane).

use super::*;

/// A corner on the GPU: its place, its place on the picture, its direction
/// (w 1: a flat face, lit from either side) and its tangent.
pub const MESH: usize = 13;
/// A copy on the GPU: its matrix (three rows), its colour, its own light
/// with its roughness, then its metalness, flags, relief and the first of
/// its pose's bones.
pub const COPY: usize = 24;
/// What a corner follows, on the GPU: four bones and how much of each.
pub const SKIN: usize = 8;

/// A part's corners as the GPU keeps them, and the ball around them.
pub struct Mesh {
    pub corners: Vec<f32>,
    /// For a part posed on the GPU: each corner's bones (SKIN numbers).
    pub skin: Vec<f32>,
    lo: V3,
    hi: V3,
    /// For each bone that moves corners: its number, and the box around them.
    holds: Vec<(usize, V3, V3)>,
    /// `game.card`'s quad: drawn cut out, and left out of the depth-only pass.
    pub card: bool,
}

/// A model at a moment of an animation: the first of its bones in
/// `Frame::bones`, and the box around each of its parts.
struct Posed {
    first: usize,
    boxes: Vec<(V3, V3)>,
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
    /// Whether they're cards (`Mesh::card`).
    pub card: bool,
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
    /// The poses' bones, each a matrix of three rows.
    pub bones: Vec<crate::gltf::Bone>,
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
    /// Each posed model's parts, as meshes (None: the long way).
    rigs: HashMap<String, Option<std::rc::Rc<Vec<usize>>>>,
    /// The frame's poses, by model, animation and time, and their bones.
    posed: HashMap<(String, usize, u32), std::rc::Rc<Posed>>,
    bones: Vec<crate::gltf::Bone>,
    open: Vec<Open>,
    find: HashMap<Key, usize>,
    cameras: Vec<[f32; 16]>,
    /// The one mesh every card is a copy of.
    card: Option<usize>,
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
    Mesh { corners, skin: Vec::new(), lo, hi, holds: Vec::new(), card: false }
}

/// A part the GPU poses: its corners before any pose, and their bones.
fn rig_mesh(part: &crate::gltf::RigPart) -> Mesh {
    let mut mesh = mesh_of(&part.tris);
    let mut holds: std::collections::BTreeMap<usize, (V3, V3)> = Default::default();
    for (i, (which, much)) in part.follows.iter().enumerate() {
        mesh.skin.extend(which.iter().map(|&b| b as f32));
        mesh.skin.extend_from_slice(much);
        let p = part.tris[i / 3].p[i % 3];
        for (&b, &w) in which.iter().zip(much) {
            if w != 0.0 {
                let (lo, hi) = holds.entry(b as usize).or_insert((p, p));
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
        }
    }
    mesh.holds = holds.into_iter().map(|(b, (lo, hi))| (b, lo, hi)).collect();
    mesh
}

/// The box around a posed part: a corner is always between the places its
/// bones would take it to, so the boxes of each bone's corners, moved with
/// it, hold them all.
fn posed_box(mesh: &Mesh, bones: &[crate::gltf::Bone]) -> (V3, V3) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (b, from, to) in &mesh.holds {
        let m = &bones[*b];
        for a in 0..3 {
            let (mut mid, mut half) = (m[a * 4 + 3], 0.0);
            for k in 0..3 {
                mid += m[a * 4 + k] * (from[k] + to[k]) / 2.0;
                half += m[a * 4 + k].abs() * (to[k] - from[k]) / 2.0;
            }
            lo[a] = lo[a].min(mid - half);
            hi[a] = hi[a].max(mid + half);
        }
    }
    (lo, hi)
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
    if OFF.with(|o| *o) || !(scale > 0.0) {
        return Ok(false);
    }
    let Some(loaded) = model_named(name) else { return Ok(false) };
    // (A pose it doesn't have: the long way says so.)
    let moment = match SCENE.with(|s| s.borrow().poses.get(name).cloned()) {
        None => None,
        Some((which, secs)) => match loaded.model.as_ref().and_then(|m| m.animation(&which)) {
            Some(k) if secs.is_finite() => Some((k, secs)),
            _ => return Ok(false),
        },
    };
    let rig = match (&moment, &loaded.model) {
        (Some(_), Some(model)) => match COPIES.with(|c| c.borrow_mut().rig(name, model)) {
            Some(r) => Some(r),
            None => return Ok(false),
        },
        _ => None,
    };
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
        let posed = match (&rig, moment, &loaded.model) {
            (Some(parts), Some((which, secs)), Some(model)) => Some(c.pose(name, parts, model, which, secs)),
            _ => None,
        };
        let parts = match (rig, c.models.get(name)) {
            (Some(r), _) => r,
            (None, Some(p)) => p.clone(),
            (None, None) => {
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
        for (k, (&mesh, &p)) in parts.iter().zip(&paints).enumerate() {
            let (first, (lo, hi)) = match &posed {
                Some(pose) => (pose.first, pose.boxes[k]),
                None => (0, (c.meshes[mesh].lo, c.meshes[mesh].hi)),
            };
            c.add(mesh, p, &m, viewport, casts && p.casts, first, lo, hi);
        }
    });
    Ok(true)
}

impl Copies {
    /// A model's parts as the GPU poses them, made the first time.
    fn rig(&mut self, name: &str, model: &crate::gltf::Model) -> Option<std::rc::Rc<Vec<usize>>> {
        if let Some(r) = self.rigs.get(name) {
            return r.clone();
        }
        let made = model.rig().map(|parts| {
            let first = self.meshes.len();
            self.meshes.extend(parts.iter().map(rig_mesh));
            std::rc::Rc::new((first..self.meshes.len()).collect::<Vec<_>>())
        });
        self.rigs.insert(name.to_string(), made.clone());
        made
    }

    /// The model at this moment, its bones worked out once a frame.
    fn pose(&mut self, name: &str, parts: &[usize], model: &crate::gltf::Model, which: usize, secs: f32) -> std::rc::Rc<Posed> {
        // (Round and round: a whole turn later is the same moment.)
        let length = model.animations[which].length;
        let secs = if length > 0.0 { secs.rem_euclid(length) } else { 0.0 };
        let key = (name.to_string(), which, secs.to_bits());
        if let Some(p) = self.posed.get(&key) {
            return p.clone();
        }
        let bones = model.bones(Some((which, secs)));
        let boxes = parts.iter().map(|&k| posed_box(&self.meshes[k], &bones)).collect();
        let pose = std::rc::Rc::new(Posed { first: self.bones.len(), boxes });
        self.bones.extend(bones);
        self.posed.insert(key, pose.clone());
        pose
    }

    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, mesh: usize, p: Paint, m: &Xform, viewport: [f32; 4], casts: bool, bones: usize, lo: V3, hi: V3) {
        let flags = if p.normal >= 0 { BUMPY } else { 0.0 } + if p.unlit { UNLIT } else { 0.0 };
        self.put(mesh, p, m, viewport, casts, lo, hi, [p.emissive[0], p.emissive[1], p.emissive[2], p.roughness, p.metalness, flags, p.relief.max(1e-3), bones as f32]);
    }

    /// A copy with its last eight numbers as given (see COPY).
    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, mesh: usize, p: Paint, m: &Xform, viewport: [f32; 4], casts: bool, lo: V3, hi: V3, rest: [f32; 8]) {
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
        to.extend_from_slice(m);
        to.extend_from_slice(&p.c);
        to.extend_from_slice(&rest);
    }
}

/// `game.card`: a picture's part standing at a place, as a copy of one quad.
/// Its matrix has the card's way across, its way up and its place; where a
/// model's own light goes is its part of the picture.
pub(super) fn card(image: i32, c: [f32; 4], m: &Xform, uv: [f32; 4]) {
    if m.iter().any(|v| !v.is_finite()) {
        return;
    }
    let camera = camera_cols();
    let viewport = STATE.with(|s| s.borrow().viewport);
    COPIES.with(|k| {
        let k = &mut *k.borrow_mut();
        let mesh = match k.card {
            Some(i) => i,
            None => {
                let (a, b, c, d) = ([-0.5, 0.0, 0.0], [0.5, 0.0, 0.0], [0.5, 1.0, 0.0], [-0.5, 1.0, 0.0]);
                let (ua, ub, uc, ud) = ([0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]);
                let mut quad = mesh_of(&[Tri { p: [a, b, c], uv: [ua, ub, uc], n: None }, Tri { p: [a, c, d], uv: [ua, uc, ud], n: None }]);
                quad.card = true;
                k.meshes.push(quad);
                *k.card.insert(k.meshes.len() - 1)
            }
        };
        if k.cameras.last() != Some(&camera) {
            k.cameras.push(camera);
        }
        k.put(mesh, Paint::plain(c, image), m, viewport, false, [-0.5, 0.0, 0.0], [0.5, 1.0, 0.0], [uv[0], uv[1], uv[2], uv[3], 0.0, CARD, 1.0, 0.0]);
    });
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
        c.posed.clear();
        c.bones.clear();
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
        let mut open = std::mem::take(&mut c.open);
        c.find.clear();
        let cameras = std::mem::take(&mut c.cameras);
        let bones = std::mem::take(&mut c.bones);
        c.posed.clear();
        if long {
            c.boxes.clear();
            // (Cards stay copies: they take no decal and throw no shadow.)
            let (cards, rest) = open.into_iter().partition(|o| c.meshes[o.mesh].card);
            open = cards;
            for o in &rest {
                for data in o.seen.chunks_exact(COPY).chain(o.unseen.chunks_exact(COPY)) {
                    draw_long(&c.meshes[o.mesh], o, data, cameras[o.camera], &bones);
                }
            }
        }
        let mut f = Frame { cameras, bones, ..Frame::default() };
        for o in open {
            f.batches.push(Batch {
                mesh: o.mesh,
                image: o.paint.image,
                normal: o.paint.normal,
                viewport: o.viewport,
                casts: o.casts,
                card: c.meshes[o.mesh].card,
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
fn draw_long(mesh: &Mesh, o: &Open, data: &[f32], camera: [f32; 16], bones: &[crate::gltf::Bone]) {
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
        .enumerate()
        .map(|(i, t)| {
            // (A posed part's corner: its place, or its direction, moved by its bones.)
            let of = |k: usize, at: usize| -> V3 {
                let v: V3 = t[k * MESH + at..k * MESH + at + 3].try_into().unwrap();
                let Some(s) = mesh.skin.get((i * 3 + k) * SKIN..(i * 3 + k + 1) * SKIN) else { return v };
                let mut out = [0.0; 3];
                for j in 0..4 {
                    if s[4 + j] != 0.0 {
                        let b = &bones[data[23] as usize + s[j] as usize];
                        for (r, to) in out.iter_mut().enumerate() {
                            *to += s[4 + j] * (b[r * 4] * v[0] + b[r * 4 + 1] * v[1] + b[r * 4 + 2] * v[2] + if at == 0 { b[r * 4 + 3] } else { 0.0 });
                        }
                    }
                }
                if at == 0 { out } else { norm(out) }
            };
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
