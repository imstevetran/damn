//! What a game's sounds sound like, apart from the device that plays them:
//! voices (samples being played, once or again and again), their volumes
//! and fades, mixed into one signal.

use crate::value::*;
use std::sync::Arc;

/// A volume that changes at once clicks: it moves over this long at least.
const SOFT: f32 = 0.005;

/// Something playing: mono samples, read at `step` per output sample (their
/// rate / the device's), so any rate plays at its pitch.
struct Voice {
    id: i64,
    samples: Arc<Vec<f32>>,
    pos: f64,
    step: f64,
    looped: bool,
    volume: f32,
    /// The volume it's moving to, and by how much per output sample.
    to: f32,
    by: f32,
    /// Stopped: gone once it's silent.
    ending: bool,
}

/// The voices playing on a device of `rate` samples a second.
pub struct Mixer {
    voices: Vec<Voice>,
    rate: f32,
}

impl Mixer {
    pub fn new(rate: f32) -> Mixer {
        Mixer { voices: Vec::new(), rate }
    }

    /// Start a voice, called `id` from here on.
    pub fn play(&mut self, id: i64, samples: Arc<Vec<f32>>, rate: u32, volume: f32, looped: bool) {
        if samples.is_empty() {
            return;
        }
        let step = rate as f64 / self.rate as f64;
        self.voices.push(Voice { id, samples, pos: 0.0, step, looped, volume, to: volume, by: 0.0, ending: false });
    }

    /// Move a voice's volume to `to` over `secs` seconds (nothing if it ended).
    pub fn fade(&mut self, id: i64, to: f32, secs: f32) {
        let over = (secs.max(SOFT) * self.rate).max(1.0);
        for v in self.voices.iter_mut().filter(|v| v.id == id && !v.ending) {
            v.to = to;
            v.by = (to - v.volume) / over;
        }
    }

    pub fn stop(&mut self, id: i64) {
        self.fade(id, 0.0, 0.0);
        self.voices.iter_mut().filter(|v| v.id == id).for_each(|v| v.ending = true);
    }

    /// The next samples, each given to all of a frame's `channels`.
    pub fn mix(&mut self, out: &mut [f32], channels: usize) {
        for frame in out.chunks_mut(channels.max(1)) {
            let mut sample = 0.0;
            for v in self.voices.iter_mut() {
                let n = v.samples.len();
                let i = v.pos as usize;
                if i < n {
                    let t = (v.pos - i as f64) as f32;
                    let next = if i + 1 < n {
                        v.samples[i + 1]
                    } else if v.looped {
                        v.samples[0]
                    } else {
                        0.0
                    };
                    sample += (v.samples[i] * (1.0 - t) + next * t) * v.volume;
                }
                v.pos += v.step;
                if v.looped && v.pos >= n as f64 {
                    v.pos %= n as f64;
                }
                if v.by != 0.0 {
                    v.volume += v.by;
                    if (v.by > 0.0) == (v.volume >= v.to) {
                        v.volume = v.to;
                        v.by = 0.0;
                    }
                }
            }
            frame.fill(sample.clamp(-1.0, 1.0));
        }
        self.voices.retain(|v| (v.pos as usize) < v.samples.len() && !(v.ending && v.by == 0.0));
    }

    /// How many are playing.
    pub fn len(&self) -> usize {
        self.voices.len()
    }
}

/// How `game.sound` was asked to play: a volume, or a record of `volume`,
/// `loop` and (for samples made in code) `rate`.
pub struct How {
    pub volume: f32,
    pub looped: bool,
    pub rate: u32,
}

pub fn how(v: Option<&V>) -> How {
    let num = |v: &V| match v {
        V::Int(n) => Some(*n as f64),
        V::Float(f) => Some(*f),
        _ => None,
    };
    let mut h = How { volume: 1.0, looped: false, rate: 44100 };
    match v {
        Some(r @ V::Rec(_)) => {
            if let Some(n) = num(&crate::interop::field_of(r, "volume")) {
                h.volume = n.clamp(0.0, 1.0) as f32;
            }
            if let Some(n) = num(&crate::interop::field_of(r, "rate")) {
                h.rate = n.clamp(1000.0, 384000.0) as u32;
            }
            h.looped = matches!(crate::interop::field_of(r, "loop"), V::Bool(true));
        }
        Some(v) => {
            if let Some(n) = num(v) {
                h.volume = n.clamp(0.0, 1.0) as f32;
            }
        }
        None => {}
    }
    h
}

/// Samples made in code, -1 to 1 (numbers past that are held there), or a
/// WAV file's bytes: the samples and their rate.
pub fn made(list: &[V], rate: u32) -> Result<(Vec<f32>, u32), String> {
    let num = |v: &V| match v {
        V::Int(n) => Ok(*n as f64),
        V::Float(f) => Ok(*f),
        other => Err(format!("its samples are numbers, not {}", show(other))),
    };
    if list.len() > 12 && list[..4].iter().zip(b"RIFF").all(|(v, b)| matches!(v, V::Int(n) if *n == *b as i64)) {
        let bytes = list.iter().map(|v| num(v).map(|n| n as u8)).collect::<Result<Vec<u8>, String>>()?;
        return crate::game::wav(&bytes);
    }
    let samples = list.iter().map(|v| num(v).map(|n| if n.is_nan() { 0.0 } else { n.clamp(-1.0, 1.0) as f32 })).collect::<Result<Vec<f32>, String>>()?;
    Ok((samples, rate))
}

/// What `game.sound` gives: a record of `stop()` and `volume(to, seconds?)`.
pub fn handle(fade: impl Fn(f32, f32) + 'static, stop: impl Fn() + 'static) -> V {
    let at = |a: &[V], i: usize| match a.get(i) {
        Some(V::Int(n)) => *n as f32,
        Some(V::Float(f)) => *f as f32,
        _ => 0.0,
    };
    rec(vec![
        (
            "stop",
            fun(move |_| {
                stop();
                Ok(V::Nil)
            }),
        ),
        (
            "volume",
            fun(move |a| {
                fade(at(&a, 0).clamp(0.0, 1.0), at(&a, 1).max(0.0));
                Ok(V::Nil)
            }),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(m: &mut Mixer, n: usize) -> Vec<f32> {
        let mut out = vec![9.0; n];
        m.mix(&mut out, 1);
        out
    }

    #[test]
    fn plays_once_or_again_and_again() {
        let mut m = Mixer::new(4.0);
        m.play(1, Arc::new(vec![0.1, 0.2, 0.3]), 4, 1.0, false);
        assert_eq!(next(&mut m, 5), [0.1, 0.2, 0.3, 0.0, 0.0]);
        assert_eq!(m.len(), 0);
        m.play(2, Arc::new(vec![0.1, 0.2, 0.3]), 4, 1.0, true);
        assert_eq!(next(&mut m, 7), [0.1, 0.2, 0.3, 0.1, 0.2, 0.3, 0.1]);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn fades_and_stops_the_one_named() {
        let mut m = Mixer::new(1000.0);
        m.play(1, Arc::new(vec![0.5]), 1000, 1.0, true);
        m.play(2, Arc::new(vec![0.25]), 1000, 1.0, true);
        m.fade(1, 0.0, 0.1);
        let out = next(&mut m, 200);
        assert!((out[0] - 0.75).abs() < 1e-4 && (out[50] - 0.5).abs() < 0.01 && (out[150] - 0.25).abs() < 1e-4, "{:?}", out);
        // It goes on, silent: a fade back in finds it.
        m.fade(1, 1.0, 0.0);
        assert!((next(&mut m, 20)[19] - 0.75).abs() < 1e-4);
        m.stop(1);
        next(&mut m, 20);
        assert_eq!(m.len(), 1);
        m.stop(2);
        next(&mut m, 20);
        assert_eq!((m.len(), next(&mut m, 1)[0]), (0, 0.0));
    }

    #[test]
    fn samples_or_a_wav_file() {
        let (s, rate) = made(&[V::Int(0), V::Float(0.5), V::Int(-3)], 8000).unwrap();
        assert_eq!((s, rate), (vec![0.0, 0.5, -1.0], 8000));
        let mut file = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x02\0\0\0".to_vec();
        file.extend([128, 255]);
        let (s, rate) = made(&file.iter().map(|b| V::Int(*b as i64)).collect::<Vec<_>>(), 1).unwrap();
        assert_eq!((s.len(), s[0], rate), (2, 0.0, 8000));
        assert!(made(&[V::Nil], 1).is_err());
    }
}
