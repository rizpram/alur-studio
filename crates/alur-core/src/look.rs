//! Colour and sound settings stored on clips and tracks. Pure values and
//! maths; the media crate turns them into pixels and samples.

use crate::time::Time;
use serde::{Deserialize, Serialize};

fn one() -> f32 {
    1.0
}

/// Primary correction. Every field at its default leaves the picture alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grade {
    pub enabled: bool,
    /// stops, -4..4
    pub exposure: f32,
    /// -1..1 around middle grey
    pub contrast: f32,
    /// 0 = grey, 1 = unchanged, 2 = double
    #[serde(default = "one")]
    pub saturation: f32,
    /// -1 cool .. 1 warm
    pub temperature: f32,
    /// -1 green .. 1 magenta
    pub tint: f32,
    /// colour wheels: offsets per channel, -1..1
    pub shadows: [f32; 3],
    pub mids: [f32; 3],
    pub highlights: [f32; 3],
    /// tone curve: output at input 0, 1/4, 1/2, 3/4 and 1
    pub curve: [f32; 5],
    /// name of a .cube file in the project's `luts` folder, applied last
    pub lut: Option<String>,
}

pub const FLAT_CURVE: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

impl Default for Grade {
    fn default() -> Self {
        Grade {
            enabled: true,
            exposure: 0.0,
            contrast: 0.0,
            saturation: 1.0,
            temperature: 0.0,
            tint: 0.0,
            shadows: [0.0; 3],
            mids: [0.0; 3],
            highlights: [0.0; 3],
            curve: FLAT_CURVE,
            lut: None,
        }
    }
}

impl Grade {
    /// True when applying it changes nothing.
    pub fn is_neutral(&self) -> bool {
        !self.enabled
            || *self
                == Grade {
                    enabled: true,
                    ..Grade::default()
                }
    }

    pub fn valid(&self) -> bool {
        let within = |v: f32, m: f32| v.is_finite() && v.abs() <= m;
        within(self.exposure, 4.0)
            && within(self.contrast, 1.0)
            && within(self.temperature, 1.0)
            && within(self.tint, 1.0)
            && (0.0..=2.0).contains(&self.saturation)
            && [self.shadows, self.mids, self.highlights]
                .iter()
                .flatten()
                .all(|v| within(*v, 1.0))
            && self.curve.iter().all(|v| (0.0..=1.0).contains(v))
    }

    /// Correct one display-referred RGB value (0..1), without the LUT file.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        // exposure and white balance act on linear light
        let gain = 2f32.powf(self.exposure);
        let wb = [
            1.0 + 0.25 * self.temperature + 0.1 * self.tint,
            1.0 - 0.15 * self.tint,
            1.0 - 0.25 * self.temperature + 0.1 * self.tint,
        ];
        let mut c = [0f32; 3];
        for i in 0..3 {
            c[i] = (rgb[i].max(0.0).powf(2.4) * gain * wb[i]).powf(1.0 / 2.4);
        }
        for i in 0..3 {
            let v = c[i];
            let x = v.clamp(0.0, 1.0);
            let (dark, light) = ((1.0 - x) * (1.0 - x), x * x);
            let mid = 1.0 - dark - light;
            c[i] = v
                + 0.25 * self.shadows[i] * dark
                + 0.25 * self.mids[i] * mid
                + 0.25 * self.highlights[i] * light;
            c[i] = (c[i] - 0.435) * (1.0 + self.contrast) + 0.435;
            c[i] = self.tone(c[i].clamp(0.0, 1.0));
        }
        let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        c.map(|v| (y + (v - y) * self.saturation).clamp(0.0, 1.0))
    }

    /// Monotone cubic through the five curve points.
    fn tone(&self, x: f32) -> f32 {
        if self.curve == FLAT_CURVE {
            return x;
        }
        let p = &self.curve;
        let d: Vec<f32> = p.windows(2).map(|w| (w[1] - w[0]) * 4.0).collect();
        let slope = |i: usize| -> f32 {
            if i == 0 {
                d[0]
            } else if i == 4 {
                d[3]
            } else if d[i - 1] * d[i] <= 0.0 {
                0.0
            } else {
                2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i])
            }
        };
        let i = ((x * 4.0) as usize).min(3);
        let t = x * 4.0 - i as f32;
        let (t2, t3) = (t * t, t * t * t);
        ((2.0 * t3 - 3.0 * t2 + 1.0) * p[i]
            + (t3 - 2.0 * t2 + t) * 0.25 * slope(i)
            + (3.0 * t2 - 2.0 * t3) * p[i + 1]
            + (t3 - t2) * 0.25 * slope(i + 1))
        .clamp(0.0, 1.0)
    }
}

/// Colour removed from a picture: pixels near `color` become transparent.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromaKey {
    /// Key colour in RGB, 0..255.
    pub color: [u8; 3],
    /// Chroma distance at or below which a pixel is fully transparent.
    pub similarity: f32,
    /// Width of the soft edge after `similarity`.
    pub smoothness: f32,
}

impl Default for ChromaKey {
    fn default() -> Self {
        ChromaKey { color: [60, 160, 70], similarity: 0.15, smoothness: 0.08 }
    }
}

impl ChromaKey {
    pub fn valid(&self) -> bool {
        self.similarity.is_finite()
            && self.smoothness.is_finite()
            && (0.0..=1.0).contains(&self.similarity)
            && (0.0..=1.0).contains(&self.smoothness)
    }
}

/// How a picture of another shape than the frame is made to fit it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// all of it, with bars beside it
    #[default]
    Whole,
    /// no bars; what sticks out is cut off
    Fill,
    /// all of it, over a blurred copy that fills the frame
    Blur,
}

/// Which part of a picture fills the frame. `Place` moves and scales the
/// result, so a zoom or a move keeps working in every shape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Framing {
    pub fit: Fit,
    /// for `Fill`: 0 shows the left (top) end, 1 the right (bottom) end
    pub x: f32,
    pub y: f32,
}

impl Default for Framing {
    fn default() -> Self {
        Framing::of(Fit::Whole)
    }
}

impl Framing {
    pub fn of(fit: Fit) -> Self {
        Framing { fit, x: 0.5, y: 0.5 }
    }
    pub fn valid(&self) -> bool {
        (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
    }
}

/// Position of a picture on the frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// offset of its centre, in widths and heights of the frame
    pub x: f32,
    pub y: f32,
    /// 1 = as large as fits the frame
    pub scale: f32,
    /// degrees, clockwise
    pub rotation: f32,
    /// 0..1
    pub opacity: f32,
    /// shares of the picture cut off at the left, top, right and bottom
    pub crop: [f32; 4],
    pub mask: Option<Mask>,
    pub blend: Blend,
}

/// How a picture mixes with what is under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
}

impl Blend {
    /// Colour that covers `under`, both 0..1.
    pub fn mix(self, under: f32, over: f32) -> f32 {
        match self {
            Blend::Normal => over,
            Blend::Multiply => under * over,
            Blend::Screen => 1.0 - (1.0 - under) * (1.0 - over),
            Blend::Overlay if under < 0.5 => 2.0 * under * over,
            Blend::Overlay => 1.0 - 2.0 * (1.0 - under) * (1.0 - over),
            Blend::Add => (under + over).min(1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskShape {
    Rect,
    Ellipse,
}

/// The part of a picture that shows, in shares of its width and height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    pub shape: MaskShape,
    /// centre, from the middle of the picture
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// width of the soft edge, as a share of the picture's height
    #[serde(default)]
    pub feather: f32,
    /// show what is outside the shape
    #[serde(default)]
    pub invert: bool,
}

/// A `Place` at a time counted from the clip's start. Cutting the front of a
/// clip moves its keys along, so the picture keeps moving as it did.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceKey {
    pub time: Time,
    pub place: Place,
}

/// The place at `t` between sorted keys; before the first and after the last
/// key it stands still.
pub fn place_at(keys: &[PlaceKey], linear: bool, t: Time) -> Place {
    let i = keys.partition_point(|k| k.time <= t);
    match (i.checked_sub(1).map(|i| keys[i]), keys.get(i)) {
        (Some(a), Some(b)) => {
            let k = ((t - a.time).to_f64() / (b.time - a.time).to_f64()) as f32;
            a.place.toward(&b.place, if linear { k } else { k * k * (3.0 - 2.0 * k) })
        }
        (Some(a), None) => a.place,
        (None, Some(b)) => b.place,
        (None, None) => Place::default(),
    }
}

impl Default for Place {
    fn default() -> Self {
        Place {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            crop: [0.0; 4],
            mask: None,
            blend: Blend::Normal,
        }
    }
}

impl Place {
    pub fn valid(&self) -> bool {
        [self.x, self.y, self.rotation].iter().all(|v| v.is_finite())
            && self.x.abs() <= 2.0
            && self.y.abs() <= 2.0
            && self.rotation.abs() <= 360.0
            && (0.05..=8.0).contains(&self.scale)
            && (0.0..=1.0).contains(&self.opacity)
            && self.crop.iter().all(|v| (0.0..=1.0).contains(v))
            && self.crop[0] + self.crop[2] <= 0.99
            && self.crop[1] + self.crop[3] <= 0.99
            && self.mask.is_none_or(|m| {
                m.x.abs() <= 1.0
                    && m.y.abs() <= 1.0
                    && (0.01..=2.0).contains(&m.w)
                    && (0.01..=2.0).contains(&m.h)
                    && (0.0..=1.0).contains(&m.feather)
            })
    }

    fn toward(&self, to: &Place, k: f32) -> Place {
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Place {
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            scale: mix(self.scale, to.scale),
            rotation: mix(self.rotation, to.rotation),
            opacity: mix(self.opacity, to.opacity),
            crop: std::array::from_fn(|i| mix(self.crop[i], to.crop[i])),
            blend: self.blend,
            mask: match (self.mask, to.mask) {
                (Some(a), Some(b)) if a.shape == b.shape && a.invert == b.invert => Some(Mask {
                    x: mix(a.x, b.x),
                    y: mix(a.y, b.y),
                    w: mix(a.w, b.w),
                    h: mix(a.h, b.h),
                    feather: mix(a.feather, b.feather),
                    ..a
                }),
                // a shape cannot turn into another; it changes at the key
                (a, _) => a,
            },
        }
    }
}

/// Track effects, applied in this order before the fader.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackFx {
    /// all effects on this track are skipped, their settings stay
    pub bypass: bool,
    /// high-pass corner in Hz
    pub low_cut: Option<f32>,
    pub eq: Option<Eq>,
    pub compressor: Option<Compressor>,
    /// dB this track drops while someone speaks
    pub duck_db: Option<f32>,
    /// someone speaks on this track, so others drop under it; without any
    /// such track the first audio track counts
    pub speech: bool,
}

/// Low shelf 120 Hz, bell 2.5 kHz, high shelf 8 kHz; gains in dB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Eq {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Compressor {
    pub threshold_db: f32,
    pub ratio: f32,
    pub makeup_db: f32,
}

impl TrackFx {
    pub fn valid(&self) -> bool {
        let within = |v: f32, a: f32, b: f32| v.is_finite() && (a..=b).contains(&v);
        self.low_cut.is_none_or(|v| within(v, 20.0, 1000.0))
            && self
                .eq
                .is_none_or(|e| [e.low, e.mid, e.high].iter().all(|v| within(*v, -18.0, 18.0)))
            && self.compressor.is_none_or(|c| {
                within(c.threshold_db, -60.0, 0.0)
                    && within(c.ratio, 1.0, 20.0)
                    && within(c.makeup_db, 0.0, 24.0)
            })
            && self.duck_db.is_none_or(|v| within(v, 0.0, 40.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Master {
    pub gain_db: f32,
    /// limiter ceiling in dBFS; None = off
    pub limiter_db: Option<f32>,
}

impl Default for Master {
    fn default() -> Self {
        Master {
            gain_db: 0.0,
            limiter_db: Some(-1.0),
        }
    }
}

impl Master {
    pub fn valid(&self) -> bool {
        (-60.0..=12.0).contains(&self.gain_db)
            && self.limiter_db.is_none_or(|v| (-20.0..=0.0).contains(&v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neutral_grade_keeps_every_colour() {
        let g = Grade::default();
        assert!(g.is_neutral() && g.valid());
        for c in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.2, 0.5, 0.9]] {
            let o = g.apply(c);
            for i in 0..3 {
                assert!((o[i] - c[i]).abs() < 1e-4, "{c:?} -> {o:?}");
            }
        }
    }

    #[test]
    fn controls_move_the_picture_the_way_their_names_say() {
        let grey = [0.5; 3];
        let with = |f: &dyn Fn(&mut Grade)| {
            let mut g = Grade::default();
            f(&mut g);
            g
        };
        assert!(with(&|g| g.exposure = 1.0).apply(grey)[1] > 0.6);
        let warm = with(&|g| g.temperature = 0.5).apply(grey);
        assert!(warm[0] > warm[2]);
        let flat = with(&|g| g.saturation = 0.0).apply([0.8, 0.2, 0.2]);
        assert!((flat[0] - flat[2]).abs() < 1e-5);
        let c = with(&|g| g.contrast = 0.5);
        assert!(c.apply([0.2; 3])[0] < 0.2 && c.apply([0.8; 3])[0] > 0.8);
        let s = with(&|g| g.shadows = [0.0, 0.0, 1.0]);
        let (dark, light) = (s.apply([0.1; 3]), s.apply([0.95; 3]));
        assert!(dark[2] - 0.1 > 0.1 && light[2] - 0.95 < 0.01);
        let curve = with(&|g| g.curve = [0.0, 0.1, 0.5, 0.9, 1.0]);
        let mut last = -1.0;
        for i in 0..=100 {
            let v = curve.apply([i as f32 / 100.0; 3])[1];
            assert!(v >= last, "curve must not fold back at {i}");
            last = v;
        }
        assert!((curve.apply([0.25; 3])[1] - 0.1).abs() < 1e-3);
    }
}
