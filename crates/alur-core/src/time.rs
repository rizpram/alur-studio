//! Rational time. Every timeline position is an exact fraction of a second,
//! so repeated edits never accumulate floating point error.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Neg, Sub};

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Exact rational number `num/den`, always normalized with `den > 0`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "(i64, i64)", into = "(i64, i64)")]
pub struct Rational {
    num: i64,
    den: i64,
}

impl TryFrom<(i64, i64)> for Rational {
    type Error = String;
    fn try_from(v: (i64, i64)) -> Result<Self, String> {
        if v.1 == 0 {
            return Err("rational with zero denominator".into());
        }
        Ok(Rational::new(v.0, v.1))
    }
}

impl From<Rational> for (i64, i64) {
    fn from(r: Rational) -> Self {
        (r.num, r.den)
    }
}

impl Rational {
    pub const ZERO: Rational = Rational { num: 0, den: 1 };

    pub fn new(num: i64, den: i64) -> Self {
        assert!(den != 0, "zero denominator");
        Self::from_i128(num as i128, den as i128)
    }

    fn from_i128(mut num: i128, mut den: i128) -> Self {
        if den < 0 {
            num = -num;
            den = -den;
        }
        let g = gcd(num, den).max(1);
        let (n, d) = (num / g, den / g);
        Rational {
            num: i64::try_from(n).expect("rational overflow"),
            den: i64::try_from(d).expect("rational overflow"),
        }
    }

    pub fn int(v: i64) -> Self {
        Rational { num: v, den: 1 }
    }
    pub fn num(&self) -> i64 {
        self.num
    }
    pub fn den(&self) -> i64 {
        self.den
    }
    pub fn is_zero(&self) -> bool {
        self.num == 0
    }
    pub fn is_negative(&self) -> bool {
        self.num < 0
    }

    pub fn mul(self, o: Rational) -> Rational {
        Self::from_i128(self.num as i128 * o.num as i128, self.den as i128 * o.den as i128)
    }
    pub fn div(self, o: Rational) -> Rational {
        assert!(o.num != 0, "division by zero");
        Self::from_i128(self.num as i128 * o.den as i128, self.den as i128 * o.num as i128)
    }

    /// floor(self) as integer
    pub fn floor(self) -> i64 {
        self.num.div_euclid(self.den)
    }
    /// round half up
    pub fn round(self) -> i64 {
        (self + Rational::new(1, 2)).floor()
    }
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// Best rational approximation with a fixed denominator (used only at
    /// I/O boundaries such as reading float seconds from a probe tool).
    pub fn from_f64(v: f64, den: i64) -> Rational {
        Rational::new((v * den as f64).round() as i64, den)
    }
}

impl Add for Rational {
    type Output = Rational;
    fn add(self, o: Rational) -> Rational {
        Self::from_i128(
            self.num as i128 * o.den as i128 + o.num as i128 * self.den as i128,
            self.den as i128 * o.den as i128,
        )
    }
}
impl Sub for Rational {
    type Output = Rational;
    fn sub(self, o: Rational) -> Rational {
        self + (-o)
    }
}
impl Neg for Rational {
    type Output = Rational;
    fn neg(self) -> Rational {
        Rational { num: -self.num, den: self.den }
    }
}
impl Ord for Rational {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.num as i128 * o.den as i128).cmp(&(o.num as i128 * self.den as i128))
    }
}
impl PartialOrd for Rational {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl fmt::Debug for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}
impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// A position in seconds (exact).
pub type Time = Rational;

/// Frame rate as frames per second, e.g. 25/1 or 30000/1001.
pub type FrameRate = Rational;

pub fn frames_to_time(frames: i64, fps: FrameRate) -> Time {
    Rational::int(frames).div(fps)
}
/// Index of the frame containing `t` (floor).
pub fn time_to_frame(t: Time, fps: FrameRate) -> i64 {
    t.mul(fps).floor()
}
/// Snap a time to the nearest frame boundary.
pub fn snap_to_frame(t: Time, fps: FrameRate) -> Time {
    frames_to_time(t.mul(fps).round(), fps)
}
pub fn is_on_frame_boundary(t: Time, fps: FrameRate) -> bool {
    t.mul(fps).den() == 1
}
pub fn samples_to_time(samples: i64, rate: i64) -> Time {
    Rational::new(samples, rate)
}
pub fn time_to_samples(t: Time, rate: i64) -> i64 {
    t.mul(Rational::int(rate)).floor()
}

/// Half-open range [start, start+duration).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: Time,
    pub duration: Time,
}

impl TimeRange {
    pub fn new(start: Time, duration: Time) -> Self {
        TimeRange { start, duration }
    }
    pub fn from_bounds(start: Time, end: Time) -> Self {
        TimeRange { start, duration: end - start }
    }
    pub fn end(&self) -> Time {
        self.start + self.duration
    }
    pub fn contains(&self, t: Time) -> bool {
        t >= self.start && t < self.end()
    }
    pub fn overlaps(&self, o: &TimeRange) -> bool {
        self.start < o.end() && o.start < self.end()
    }
    pub fn intersection(&self, o: &TimeRange) -> Option<TimeRange> {
        let s = self.start.max(o.start);
        let e = self.end().min(o.end());
        (s < e).then(|| TimeRange::from_bounds(s, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntsc_frames_are_exact() {
        let fps = Rational::new(30000, 1001);
        let mut t = Rational::ZERO;
        for _ in 0..108_000 {
            t = t + frames_to_time(1, fps);
        }
        // one hour of 29.97 frames accumulates exactly
        assert_eq!(t, frames_to_time(108_000, fps));
        assert_eq!(time_to_frame(t, fps), 108_000);
        assert!(is_on_frame_boundary(t, fps));
    }

    #[test]
    fn sample_accuracy() {
        let t = samples_to_time(48_001, 48_000);
        assert_eq!(time_to_samples(t, 48_000), 48_001);
        // 44.1k sample time is not a 25fps frame boundary
        assert!(!is_on_frame_boundary(samples_to_time(1, 44_100), Rational::int(25)));
    }

    #[test]
    fn snap_and_round() {
        let fps = Rational::int(25);
        assert_eq!(snap_to_frame(Rational::new(39, 1000), fps), Rational::new(1, 25));
        assert_eq!(Rational::new(-1, 2).floor(), -1);
        assert_eq!(Rational::new(5, 2).round(), 3);
    }

    #[test]
    fn range_ops() {
        let a = TimeRange::new(Rational::int(1), Rational::int(4));
        let b = TimeRange::new(Rational::int(3), Rational::int(4));
        assert!(a.overlaps(&b));
        assert_eq!(a.intersection(&b).unwrap(), TimeRange::from_bounds(Rational::int(3), Rational::int(5)));
        assert!(!a.contains(Rational::int(5)));
    }

    #[test]
    fn serde_roundtrip() {
        let r = Rational::new(30000, 1001);
        let s = serde_json::to_string(&r).unwrap();
        assert_eq!(s, "[30000,1001]");
        assert_eq!(serde_json::from_str::<Rational>(&s).unwrap(), r);
        assert!(serde_json::from_str::<Rational>("[1,0]").is_err());
    }
}
