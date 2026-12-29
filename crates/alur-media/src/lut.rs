//! Colour correction as a 3D table. Preview and export bake the same grades
//! into the same table, so what is graded is what is exported.

use alur_core::look::Grade;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const N: usize = 33;

/// A cube of RGB outputs, red index fastest.
#[derive(Clone, Debug)]
pub struct Cube {
    pub size: usize,
    min: [f32; 3],
    max: [f32; 3],
    data: Vec<[f32; 3]>,
}

impl Cube {
    pub fn parse(text: &str) -> Result<Cube> {
        let mut size = 0usize;
        let (mut min, mut max) = ([0f32; 3], [1f32; 3]);
        let mut data = vec![];
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("TITLE") {
                continue;
            }
            let nums = |s: &str| -> Result<[f32; 3]> {
                let v: Vec<f32> = s.split_whitespace().map(|x| x.parse()).collect::<std::result::Result<_, _>>().with_context(|| format!("line {} is not three numbers", i + 1))?;
                let v: [f32; 3] = v.try_into().map_err(|_| anyhow!("line {} is not three numbers", i + 1))?;
                if v.iter().any(|x| !x.is_finite()) {
                    bail!("line {} is not three numbers", i + 1);
                }
                Ok(v)
            };
            if let Some(v) = line.strip_prefix("LUT_3D_SIZE") {
                size = v.trim().parse().context("LUT_3D_SIZE is not a number")?;
                if !(2..=129).contains(&size) {
                    bail!("LUT_3D_SIZE {size} is outside 2 to 129");
                }
            } else if let Some(v) = line.strip_prefix("DOMAIN_MIN") {
                min = nums(v)?;
            } else if let Some(v) = line.strip_prefix("DOMAIN_MAX") {
                max = nums(v)?;
            } else if line.starts_with("LUT_1D_SIZE") {
                bail!("this is a 1D LUT; only 3D .cube files are supported");
            } else if line.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.' || c == '+') {
                data.push(nums(line)?);
            }
        }
        if size == 0 {
            bail!("no LUT_3D_SIZE in the file");
        }
        if data.len() != size * size * size {
            bail!("expected {} rows for size {size}, found {}", size * size * size, data.len());
        }
        if (0..3).any(|i| max[i] <= min[i]) {
            bail!("the input domain is empty");
        }
        Ok(Cube { size, min, max, data })
    }

    pub fn load(path: &Path) -> Result<Cube> {
        if std::fs::metadata(path)?.len() > 64 << 20 {
            bail!("the file is too large for a LUT");
        }
        Cube::parse(&String::from_utf8_lossy(&std::fs::read(path)?))
    }

    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let mut lo = [0usize; 3];
        let mut t = [0f32; 3];
        for i in 0..3 {
            let x = ((rgb[i] - self.min[i]) / (self.max[i] - self.min[i])).clamp(0.0, 1.0) * (n - 1) as f32;
            lo[i] = (x as usize).min(n - 2);
            t[i] = x - lo[i] as f32;
        }
        let at = |r: usize, g: usize, b: usize| self.data[(lo[0] + r) + (lo[1] + g) * n + (lo[2] + b) * n * n];
        let mut out = [0f32; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let x = |g, b| at(0, g, b)[c] * (1.0 - t[0]) + at(1, g, b)[c] * t[0];
            let y = |b| x(0, b) * (1.0 - t[1]) + x(1, b) * t[1];
            *o = y(0) * (1.0 - t[2]) + y(1) * t[2];
        }
        out
    }

    /// Correct the columns from `from_x` on of a tightly packed RGBA picture.
    pub fn apply_rgba(&self, px: &mut [u8], width: usize, from_x: usize) {
        if width == 0 || px.is_empty() {
            return;
        }
        let rows = px.len() / (width * 4);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        let part = rows.div_ceil(threads).max(1) * width * 4;
        std::thread::scope(|s| {
            for chunk in px.chunks_mut(part) {
                s.spawn(move || {
                    for row in chunk.chunks_mut(width * 4) {
                        for p in row.chunks_mut(4).skip(from_x) {
                            let o = self.sample([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
                            for i in 0..3 {
                                p[i] = (o[i] * 255.0 + 0.5) as u8;
                            }
                        }
                    }
                });
            }
        });
    }
}

/// Bakes stacks of grades and keeps the recent ones.
#[derive(Default)]
pub struct Grader {
    pub lut_dir: PathBuf,
    baked: HashMap<String, Arc<Cube>>,
    files: HashMap<String, Arc<Cube>>,
}

impl Grader {
    pub fn new(lut_dir: PathBuf) -> Self {
        Grader { lut_dir, ..Default::default() }
    }

    /// Forget tables read from disk (a LUT file was added or replaced).
    pub fn refresh(&mut self) {
        self.baked.clear();
        self.files.clear();
    }

    fn file(&mut self, name: &str) -> Result<Arc<Cube>> {
        if let Some(c) = self.files.get(name) {
            return Ok(c.clone());
        }
        // names only: a project must not reach outside its own folder
        let base = Path::new(name).file_name().ok_or_else(|| anyhow!("LUT without a name"))?;
        let c = Arc::new(Cube::load(&self.lut_dir.join(base)).with_context(|| format!("LUT {name}"))?);
        self.files.insert(name.into(), c.clone());
        Ok(c)
    }

    /// `None` when there is nothing to correct.
    pub fn bake(&mut self, grades: &[Grade]) -> Result<Option<Arc<Cube>>> {
        if grades.iter().all(Grade::is_neutral) {
            return Ok(None);
        }
        let key = serde_json::to_string(grades)?;
        if let Some(c) = self.baked.get(&key) {
            return Ok(Some(c.clone()));
        }
        let mut luts = vec![];
        for g in grades {
            luts.push(match (&g.lut, g.enabled) {
                (Some(name), true) => Some(self.file(name)?),
                _ => None,
            });
        }
        let mut data = Vec::with_capacity(N * N * N);
        let step = |i: usize| i as f32 / (N - 1) as f32;
        for b in 0..N {
            for g in 0..N {
                for r in 0..N {
                    let mut c = [step(r), step(g), step(b)];
                    for (grade, lut) in grades.iter().zip(&luts) {
                        if grade.enabled {
                            c = grade.apply(c);
                        }
                        if let Some(l) = lut {
                            c = l.sample(c).map(|v| v.clamp(0.0, 1.0));
                        }
                    }
                    data.push(c);
                }
            }
        }
        let cube = Arc::new(Cube { size: N, min: [0.0; 3], max: [1.0; 3], data });
        if self.baked.len() >= 64 {
            self.baked.clear();
        }
        self.baked.insert(key, cube.clone());
        Ok(Some(cube))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(f: impl Fn([f32; 3]) -> [f32; 3]) -> String {
        let mut s = String::from("TITLE \"t\"\nLUT_3D_SIZE 2\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    let o = f([r as f32, g as f32, b as f32]);
                    s += &format!("{} {} {}\n", o[0], o[1], o[2]);
                }
            }
        }
        s
    }

    #[test]
    fn cube_files_map_colours_and_bad_ones_say_why() {
        let swap = Cube::parse(&cube(|c| [c[2], c[1], c[0]])).unwrap();
        let o = swap.sample([0.25, 0.5, 1.0]);
        assert!((o[0] - 1.0).abs() < 1e-5 && (o[1] - 0.5).abs() < 1e-5 && (o[2] - 0.25).abs() < 1e-5);
        assert!(Cube::parse("hello").unwrap_err().to_string().contains("LUT_3D_SIZE"));
        let short = cube(|c| c).lines().take(7).collect::<Vec<_>>().join("\n");
        assert!(Cube::parse(&short).unwrap_err().to_string().contains("expected 8 rows"));
        assert!(Cube::parse("LUT_1D_SIZE 4\n0 0 0").unwrap_err().to_string().contains("1D"));
    }

    #[test]
    fn baked_table_matches_the_maths_and_splits_the_picture() {
        let g = Grade { exposure: 0.35, contrast: 0.2, saturation: 1.3, temperature: 0.2, shadows: [0.0, 0.05, 0.1], ..Grade::default() };
        let mut gr = Grader::new(PathBuf::new());
        assert!(gr.bake(&[Grade::default()]).unwrap().is_none());
        let c = gr.bake(std::slice::from_ref(&g)).unwrap().unwrap();
        for i in 0..200 {
            let x = [(i * 37 % 101) as f32 / 101.0, (i * 53 % 97) as f32 / 97.0, (i * 71 % 89) as f32 / 89.0];
            let (a, b) = (c.sample(x), g.apply(x));
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 0.02, "{x:?}: table {a:?}, maths {b:?}");
            }
        }
        let mut px = [100u8, 100, 100, 255].repeat(8);
        c.apply_rgba(&mut px, 4, 2);
        assert_eq!(&px[..8], &[100, 100, 100, 255, 100, 100, 100, 255]);
        assert_ne!(&px[8..11], &[100, 100, 100]);
        assert!(gr.bake(&[Grade { lut: Some("none.cube".into()), ..g }]).is_err());
    }
}
