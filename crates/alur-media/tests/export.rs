//! Export through the preview compositor and the playback mixer: colours,
//! frame counts, framing, loudness and what a cancelled export leaves.

use alur_core::look::{ChromaKey, Framing, Grade, Master};
use alur_core::model::{new_id, Id};
use alur_core::render::{AudioSegment, Layer, RenderPlan, VideoSegment};
use alur_core::time::Rational;
use alur_media::decode::VideoReader;
use alur_media::export::{export_stem, export_with, ExportSettings, MediaRef, Options, CANCELLED};
use alur_media::proxy::{count_video_packets, make_proxy, ProxyCodec};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Fx {
    dir: PathBuf,
    id: Id,
    media: HashMap<Id, MediaRef>,
}
impl Drop for Fx {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// 4 s: left half red, right half blue, with a quiet tone.
fn setup(name: &str) -> Fx {
    let dir = std::env::temp_dir().join(format!("alur-export-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("src.mp4");
    let ok = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=0xc83c28:s=640x720:r=25:d=4,format=gbrp[a];color=0x2850b4:s=640x720:r=25:d=4,format=gbrp[b];[a][b]hstack,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"])
        .args(["-f", "lavfi", "-i", "sine=440:r=48000:d=4,volume=0.3"])
        .args(["-c:v", "libx264", "-crf", "10", "-colorspace", "bt709", "-c:a", "pcm_s16le", "-f", "mov"])
        .arg(&src)
        .status()
        .unwrap()
        .success();
    assert!(ok, "fixture");
    let id = new_id();
    Fx { dir, id, media: HashMap::from([(id, MediaRef { path: src, fps: Rational::int(25) })]) }
}

fn plan(id: Id) -> RenderPlan {
    let int = Rational::int;
    RenderPlan {
        frame_rate: int(25),
        size: (1920, 1080),
        total_frames: 100,
        video: vec![
            VideoSegment { start_frame: 0, frames: 60, layers: vec![Layer { asset_id: id, source_in: int(1), speed: Rational::int(1), speed_keys: vec![], grades: vec![], places: vec![], fades: vec![], framing: Framing::default(), chroma: None }] },
            VideoSegment { start_frame: 60, frames: 40, layers: vec![Layer { asset_id: id, source_in: int(0), speed: Rational::int(1), speed_keys: vec![], grades: vec![Grade { saturation: 0.0, ..Grade::default() }], places: vec![], fades: vec![], framing: Framing::default(), chroma: None }] },
        ],
        audio: vec![AudioSegment { track_index: 1, start: int(0), duration: int(4), asset_id: id, source_in: int(0), speed: Rational::int(1), speed_keys: vec![], gain_db: 0.0, fades: vec![], joined_in: false, joined_out: false }],
        texts: vec![],
        see_through: Default::default(),
        tracks: vec![],
        master: Master::default(),
    }
}

fn settings(w: u32, h: u32) -> ExportSettings {
    ExportSettings { width: w, height: h, ..ExportSettings::h264_1080p() }
}

fn opt(progress: &mut dyn FnMut(f64) -> bool) -> Options<'_> {
    Options { range: None, aspect: 16.0 / 9.0, pos: (0.5, 0.5), lut_dir: PathBuf::new(), target_lufs: None, progress }
}

/// Colour at a relative position of frame `k`.
fn colour(path: &Path, k: i64, x: f64) -> [i32; 3] {
    let mut r = VideoReader::open(path, 64, 64, ffmpeg_next::format::Pixel::RGBA, 1).unwrap();
    let f = r.seek_near(k).unwrap().unwrap();
    let at = 32 * f.stride + (64.0 * x) as usize * 4;
    [f.data[at] as i32, f.data[at + 1] as i32, f.data[at + 2] as i32]
}

fn close(a: [i32; 3], b: [i32; 3], tol: i32) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() <= tol), "{a:?} is not {b:?}");
}

const RED: [i32; 3] = [200, 60, 40];
const BLUE: [i32; 3] = [40, 80, 180];

#[test]
fn colours_cuts_and_correction_survive_export() {
    let fx = setup("colour");
    let src = &fx.media[&fx.id].path;
    close(colour(src, 0, 0.25), RED, 5);
    let proxy = make_proxy(src, &fx.dir, ProxyCodec::Mjpeg, 720, 4.0).unwrap();
    close(colour(&proxy.path, 0, 0.25), RED, 6);
    close(colour(&proxy.path, 0, 0.75), BLUE, 6);

    let out = fx.dir.join("a.mp4");
    let mut seen = vec![];
    let mut p = |v| {
        seen.push(v);
        true
    };
    let r = export_with(&plan(fx.id), &fx.media, &settings(640, 360), &out, opt(&mut p)).unwrap();
    assert_eq!(count_video_packets(&out).unwrap(), 100);
    assert!(seen.windows(2).all(|w| w[1] >= w[0]) && *seen.last().unwrap() == 1.0, "progress only grows");
    close(colour(&out, 30, 0.25), RED, 6);
    close(colour(&out, 30, 0.75), BLUE, 6);
    let grey = colour(&out, 70, 0.25);
    assert!((grey[0] - grey[2]).abs() <= 4, "second clip is desaturated: {grey:?}");
    assert!(r.loudness.unwrap().integrated.is_some());
    let left: Vec<_> = std::fs::read_dir(&fx.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.contains("partial")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn vertical_framing_range_loudness_and_stem() {
    let fx = setup("frame");
    let (a, b) = (fx.dir.join("l.mp4"), fx.dir.join("r.mp4"));
    let mut yes = |_| true;
    let o = Options { pos: (0.0, 0.5), range: Some((10, 45)), ..opt(&mut yes) };
    export_with(&plan(fx.id), &fx.media, &settings(180, 320), &a, o).unwrap();
    assert_eq!(count_video_packets(&a).unwrap(), 35);
    close(colour(&a, 0, 0.5), RED, 6);
    let mut yes = |_| true;
    let o = Options { pos: (1.0, 0.5), target_lufs: Some(-14.0), ..opt(&mut yes) };
    let r = export_with(&plan(fx.id), &fx.media, &settings(180, 320), &b, o).unwrap();
    close(colour(&b, 0, 0.5), BLUE, 6);
    let l = r.loudness.unwrap();
    assert!((l.integrated.unwrap() + 14.0).abs() < 0.3, "{l:?}");
    assert_eq!(l.clipped, 0);

    let w = fx.dir.join("stem.wav");
    export_stem(&plan(fx.id), &fx.media, 1, (0, 50), &w, |_| true).unwrap();
    let s = alur_media::decode::decode_audio_mono(&w, 48_000).unwrap();
    assert_eq!(s.len(), 96_000);
    assert!(s.iter().any(|v| v.abs() > 0.02));
}

#[test]
fn a_stopped_or_failed_export_leaves_nothing_behind() {
    let fx = setup("stop");
    let out = fx.dir.join("a.mp4");
    let mut n = 0;
    let mut stop = |_| {
        n += 1;
        n < 30
    };
    let e = export_with(&plan(fx.id), &fx.media, &settings(640, 360), &out, opt(&mut stop)).unwrap_err();
    assert_eq!(e.to_string(), CANCELLED);
    let mut yes = |_| true;
    let bad = ExportSettings { video_args: vec!["-c:v".into(), "no_such_encoder".into()], ..settings(640, 360) };
    let e = export_with(&plan(fx.id), &fx.media, &bad, &out, opt(&mut yes)).unwrap_err();
    assert!(e.to_string().starts_with("encoder:"), "{e}");
    let names: Vec<_> = std::fs::read_dir(&fx.dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["src.mp4"]);
}

#[test]
fn chroma_key_removes_the_key_colour_the_same_way_in_preview_and_export() {
    use alur_media::preview::{chroma_matte, Preview, PreviewSource};
    let fx = setup("chroma");
    let int = Rational::int;
    let key = ChromaKey { color: [200, 60, 40], similarity: 0.3, smoothness: 0.1 };
    assert_eq!(chroma_matte(key, [200.0, 60.0, 40.0]), 0.0);
    assert!(chroma_matte(key, [40.0, 80.0, 180.0]) > 0.99);
    let mut p = plan(fx.id);
    let full = p.video[0].layers[0].clone();
    let grey = Layer { grades: vec![Grade { saturation: 0.0, ..Grade::default() }], chroma: None, ..full.clone() };
    let keyed = Layer { chroma: Some(key), ..full };
    p.video = vec![VideoSegment { start_frame: 0, frames: 25, layers: vec![grey, keyed] }];
    p.total_frames = 25;
    p.audio.clear();
    let mut pv = Preview::new(640, 360);
    pv.set_source(fx.id, PreviewSource { path: fx.media[&fx.id].path.clone(), fps: int(25) });
    let frame = pv.frame(&p, 5).unwrap();
    let at = |x: usize| { let i = (180 * 640 + x) * 4; [frame.rgba[i] as i32, frame.rgba[i + 1] as i32, frame.rgba[i + 2] as i32] };
    let grey_preview = |c: [i32; 3]| c.iter().max().unwrap() - c.iter().min().unwrap() < 12;
    assert!(grey_preview(at(160)), "green-screen side should show the grey layer below: {:?}", at(160));
    assert!(at(480)[2] > at(480)[0] + 80 && at(480)[2] > 130, "blue side stays: {:?}", at(480));
    let out = fx.dir.join("chroma.mp4");
    let mut yes = |_| true;
    export_with(&p, &fx.media, &settings(640, 360), &out, opt(&mut yes)).unwrap();
    let (l, r) = (colour(&out, 5, 0.25), colour(&out, 5, 0.75));
    assert!(grey_preview(l), "export left is grey: {l:?}");
    assert!(r[2] > r[0] + 80 && r[2] > 130, "export right is blue: {r:?}");
    for (a, b) in at(160).into_iter().zip(l) { assert!((a - b).abs() <= 12, "left preview {:?} vs export {l:?}", at(160)); }
    for (a, b) in at(480).into_iter().zip(r) { assert!((a - b).abs() <= 12, "right preview {:?} vs export {r:?}", at(480)); }
}

#[test]
fn a_correction_does_not_bring_the_key_colour_back() {
    use alur_media::preview::{Preview, PreviewSource};
    let fx = setup("keygrade");
    let key = ChromaKey { color: [200, 60, 40], similarity: 0.3, smoothness: 0.1 };
    let looks = [Grade { saturation: 0.0, ..Grade::default() }, Grade { exposure: -1.5, ..Grade::default() }];
    let full = plan(fx.id).video[0].layers[0].clone();
    let mut p = plan(fx.id);
    p.video = looks
        .into_iter()
        .enumerate()
        .map(|(i, g)| VideoSegment { start_frame: i as i64 * 10, frames: 10, layers: vec![Layer { chroma: Some(key), grades: vec![g], ..full.clone() }] })
        .collect();
    p.total_frames = 20;
    p.audio.clear();
    let out = fx.dir.join("keygrade.mp4");
    let mut yes = |_| true;
    export_with(&p, &fx.media, &settings(640, 360), &out, opt(&mut yes)).unwrap();
    let mut pv = Preview::new(640, 360);
    pv.set_source(fx.id, PreviewSource { path: fx.media[&fx.id].path.clone(), fps: Rational::int(25) });
    for k in [5, 15] {
        let f = pv.frame(&p, k).unwrap();
        let at = |x: usize| { let i = (180 * 640 + x) * 4; [f.rgba[i] as i32, f.rgba[i + 1] as i32, f.rgba[i + 2] as i32] };
        close(at(160), [0, 0, 0], 2);
        assert!(at(480)[2] > 25, "the rest stays: {:?}", at(480));
        close(colour(&out, k, 0.25), at(160), 6);
        close(colour(&out, k, 0.75), at(480), 6);
    }
}

#[test]
fn placed_pictures_and_dissolves_blend() {
    use alur_core::look::{Blend, Mask, MaskShape, Place};
    use alur_core::render::Placed;
    use alur_core::render::Fade;
    use alur_media::preview::{Preview, PreviewSource};
    let fx = setup("place");
    let int = Rational::int;
    let mut p = plan(fx.id);
    let full = p.video[0].layers[0].clone();
    // grey underneath, the red and blue picture at half size, a quarter to the right
    let under = Layer { grades: p.video[1].layers[0].grades.clone(), ..full.clone() };
    let mut top = Layer { places: vec![Placed::still(Place { x: 0.25, scale: 0.5, ..Place::default() })], ..full.clone() };
    p.video[0].layers = vec![under.clone(), top.clone()];
    let mut pv = Preview::new(640, 360);
    pv.set_source(fx.id, PreviewSource { path: fx.media[&fx.id].path.clone(), fps: int(25) });
    let mut at = |p: &RenderPlan, k: i64, x: usize, y: usize| {
        let f = pv.frame(p, k).unwrap();
        let i = (y * 640 + x) * 4;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
    };
    let grey = |c: [u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap() < 8;
    let red = |c: [u8; 3]| c[0] > 170 && c[2] < 70;
    let blue = |c: [u8; 3]| c[2] > 150 && c[0] < 70;
    assert!(grey(at(&p, 5, 100, 180)) && grey(at(&p, 5, 480, 40)));
    assert!(red(at(&p, 5, 400, 180)) && blue(at(&p, 5, 560, 180)));
    // crop takes away the red half, an ellipse the corners, inverted the middle
    let mut cut = |crop: [f32; 4], mask: Option<Mask>| {
        top.places = vec![Placed::still(Place { x: 0.25, scale: 0.5, crop, mask, ..Place::default() })];
        p.video[0].layers[1] = top.clone();
        [400, 440, 560].map(|x| at(&p, 5, x, if x == 440 { 180 } else { 100 }))
    };
    let [a, _, b] = cut([0.5, 0.0, 0.0, 0.0], None);
    assert!(grey(a) && blue(b), "{a:?} {b:?}");
    let round = Mask { shape: MaskShape::Ellipse, x: 0.0, y: 0.0, w: 0.8, h: 0.8, feather: 0.0, invert: false };
    let [a, m, b] = cut([0.0; 4], Some(round));
    assert!(grey(a) && red(m) && grey(b), "{a:?} {m:?} {b:?}");
    let [a, m, b] = cut([0.0; 4], Some(Mask { invert: true, ..round }));
    assert!(red(a) && grey(m) && blue(b), "{a:?} {m:?} {b:?}");
    top.places = vec![Placed::still(Place { x: 0.25, scale: 0.5, ..Place::default() })];
    // red over grey: multiply darkens every channel, screen lightens it
    let mut mode = |blend: Blend| {
        p.video[0].layers[1] = Layer { places: vec![Placed::still(Place { blend, ..Place::default() })], ..top.clone() };
        at(&p, 5, 100, 180)
    };
    let (n, m, s) = (mode(Blend::Normal), mode(Blend::Multiply), mode(Blend::Screen));
    p.video[0].layers.truncate(1);
    let g = at(&p, 5, 100, 180);
    for c in 0..3 {
        let (u, o) = (g[c] as f32 / 255.0, n[c] as f32 / 255.0);
        assert!((m[c] as f32 - u * o * 255.0).abs() < 3.0 && (s[c] as f32 - (u + o - u * o) * 255.0).abs() < 3.0, "{g:?} {n:?} {m:?} {s:?}");
    }
    p.video[0].layers.push(top.clone());
    // half a turn swaps the sides
    top.places[0].keys[0].place.rotation = 180.0;
    p.video[0].layers[1] = top.clone();
    assert!(blue(at(&p, 5, 400, 180)) && red(at(&p, 5, 560, 180)));
    // half way through a dissolve from grey: between both pictures
    let ramp = Fade { start: int(0), end: int(2), fade_in: int(2), fade_out: int(0) };
    p.video[0].layers = vec![under, Layer { fades: vec![ramp], ..full }];
    let (a, m, b) = (at(&p, 0, 100, 180), at(&p, 25, 100, 180), at(&p, 49, 100, 180));
    assert!(grey(a) && red(b), "{a:?} {b:?}");
    assert!((m[0] as i32 - (a[0] as i32 + 200) / 2).abs() < 8, "{a:?} {m:?} {b:?}");
}

#[test]
fn a_speed_ramp_shows_the_same_picture_in_preview_and_export() {
    use alur_core::model::SpeedKey;
    use alur_media::preview::{Preview, PreviewSource};
    let fx = setup("ramp");
    // brightness follows time, so a frame tells where in the source it is
    let src = fx.dir.join("grey.mp4");
    let ok = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=black:s=320x180:r=25:d=4,format=gray,geq=lum='20+2*N',format=yuv420p", "-c:v", "libx264", "-crf", "8"])
        .arg(&src)
        .status()
        .unwrap()
        .success();
    assert!(ok, "fixture");
    let id = new_id();
    let media = HashMap::from([(id, MediaRef { path: src.clone(), fps: Rational::int(25) })]);
    let key = |t: i64, a, b| SpeedKey { time: Rational::new(t, 25), speed: Rational::new(a, b) };
    let mut p = plan(fx.id);
    let layer = Layer { asset_id: id, source_in: Rational::ZERO, speed: Rational::new(5, 4), speed_keys: vec![key(0, 1, 2), key(80, 2, 1)], ..p.video[0].layers[0].clone() };
    p.video = vec![VideoSegment { start_frame: 0, frames: 80, layers: vec![layer] }];
    p.total_frames = 80;
    p.audio.clear();
    let out = fx.dir.join("ramp.mp4");
    let mut yes = |_| true;
    export_with(&p, &media, &settings(320, 180), &out, opt(&mut yes)).unwrap();
    let mut pv = Preview::new(320, 180);
    pv.set_source(id, PreviewSource { path: src, fps: Rational::int(25) });
    let mut seen = vec![];
    for k in [0i64, 20, 40, 60, 79] {
        // n = 0.5 k + 1.5 k² / 160
        let n = (0.5 * k as f64 + 1.5 * (k * k) as f64 / 160.0 + 1e-6).floor() as i64;
        let f = pv.frame(&p, k).unwrap();
        assert_eq!(f.source_frame, Some(n), "timeline frame {k}");
        let shown = f.rgba[(90 * 320 + 160) * 4] as i32;
        let written = colour(&out, k, 0.5)[0];
        assert!((shown - written).abs() <= 4, "frame {k}: preview {shown}, export {written}");
        seen.push(shown);
    }
    assert!(seen.windows(2).all(|w| w[1] > w[0] + 5), "{seen:?}");
}

/// Transparent media as motion graphics tools write it: the colour below
/// shows around it, in the preview and in the exported file.
#[test]
fn transparent_media_and_moving_text_export_as_previewed() {
    use alur_core::model::{Motion, Subtitle, TextStyle, ACCENT};
    use alur_core::render::TextCue;
    use alur_media::preview::{Preview, PreviewSource};
    let fx = setup("alpha");
    let size = (640usize, 360usize);
    for (name, args) in [
        ("a.mov", vec!["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le"]),
        ("a.webm", vec!["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-b:v", "2M", "-deadline", "realtime", "-cpu-used", "8"]),
    ] {
        let path = fx.dir.join(name);
        let made = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=black@0:s=1280x720:r=25:d=4,format=rgba,drawbox=x=0:y=0:w=640:h=360:color=0x20c040@1:t=fill:replace=1,scale=out_color_matrix=bt709:out_range=tv,format=yuva444p"])
            .args(args)
            .args(["-colorspace", "bt709"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success(), "{name}");
        let asset = alur_media::probe::probe(&path).unwrap();
        assert!(asset.see_through(), "{name}");
        assert!(!alur_media::probe::probe(&fx.media[&fx.id].path).unwrap().see_through());
        let mut p = plan(fx.id);
        let mut media: HashMap<Id, MediaRef> = HashMap::from([(fx.id, MediaRef { path: fx.media[&fx.id].path.clone(), fps: Rational::int(25) })]);
        media.insert(asset.id, MediaRef { path: path.clone(), fps: Rational::int(25) });
        let over = Layer { asset_id: asset.id, ..p.video[0].layers[0].clone() };
        p.video[0].layers.push(over);
        p.see_through.insert(asset.id);
        let t = Subtitle::still(alur_core::time::TimeRange::new(Rational::ZERO, Rational::int(2)), String::new(), TextStyle::Chart);
        assert_eq!(t.accent, ACCENT);
        p.texts = vec![TextCue { start_frame: 0, end_frame: 50, text: "Kota\nJakarta: 45\nBandung: 30".into(), style: TextStyle::Chart, motion: Motion::Grow, accent: ACCENT }];
        let mut pv = Preview::new(size.0 as u32, size.1 as u32);
        for (id, m) in &media {
            pv.set_source(*id, PreviewSource { path: m.path.clone(), fps: m.fps });
        }
        let out = fx.dir.join(format!("{name}.mp4"));
        let mut yes = |_| true;
        export_with(&p, &media, &settings(size.0 as u32, size.1 as u32), &out, opt(&mut yes)).unwrap();
        for k in [6, 14, 30] {
            let a = pv.frame(&p, k).unwrap().rgba;
            let px = |x: usize, y: usize| { let i = (y * size.0 + x) * 4; [a[i] as i32, a[i + 1] as i32, a[i + 2] as i32] };
            close(px(20, 20), [32, 192, 64], 12);
            close(px(20, 340), RED, 12);
            close(px(620, 20), BLUE, 12);
            let mut r = VideoReader::open(&out, size.0 as u32, size.1 as u32, ffmpeg_next::format::Pixel::RGBA, 1).unwrap();
            let f = r.seek_near(k).unwrap().unwrap();
            let mut sum = 0u64;
            for y in 0..size.1 {
                for x in 0..size.0 * 4 {
                    sum += f.data[y * f.stride + x].abs_diff(a[y * size.0 * 4 + x]) as u64;
                }
            }
            let off = sum as f64 / a.len() as f64;
            assert!(off < 3.0, "{name} frame {k}: {off} per channel");
        }
    }
}

/// Everything that decides what shows below, on one clip: its own
/// transparency, a chroma key, a correction and a speed ramp.
#[test]
fn a_transparent_clip_can_be_keyed_corrected_and_ramped() {
    use alur_core::model::SpeedKey;
    use alur_media::preview::{Preview, PreviewSource};
    let fx = setup("together");
    let path = fx.dir.join("a.mov");
    // top left green, top right a grey that brightens, the rest transparent
    let made = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=black@0:s=640x360:r=25:d=4,format=rgba,geq=r='if(lt(X,320),32,40+N)':g='if(lt(X,320),192,40+N)':b='if(lt(X,320),64,40+N)':a='if(lt(Y,180),255,0)',scale=out_color_matrix=bt709:out_range=tv"])
        .args(["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le", "-colorspace", "bt709"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let id = new_id();
    let fps = Rational::int(25);
    let media = HashMap::from([(fx.id, MediaRef { path: fx.media[&fx.id].path.clone(), fps }), (id, MediaRef { path: path.clone(), fps })]);
    let mut p = plan(fx.id);
    let below = p.video[0].layers[0].clone();
    let key = |t: i64, a, b| SpeedKey { time: Rational::new(t, 25), speed: Rational::new(a, b) };
    let over = Layer {
        asset_id: id,
        source_in: Rational::ZERO,
        speed: Rational::new(5, 4),
        speed_keys: vec![key(0, 1, 2), key(60, 2, 1)],
        chroma: Some(ChromaKey { color: [32, 192, 64], similarity: 0.15, smoothness: 0.08 }),
        grades: vec![Grade { saturation: 0.0, ..Grade::default() }],
        ..below.clone()
    };
    p.video = vec![VideoSegment { start_frame: 0, frames: 60, layers: vec![below, over] }];
    p.total_frames = 60;
    p.audio.clear();
    p.see_through.insert(id);
    let out = fx.dir.join("together.mp4");
    let mut yes = |_| true;
    export_with(&p, &media, &settings(640, 360), &out, opt(&mut yes)).unwrap();
    let mut pv = Preview::new(640, 360);
    for (id, m) in &media {
        pv.set_source(*id, PreviewSource { path: m.path.clone(), fps: m.fps });
    }
    for k in [0i64, 30, 55] {
        let a = pv.frame(&p, k).unwrap().rgba;
        let mut r = VideoReader::open(&out, 640, 360, ffmpeg_next::format::Pixel::RGBA, 1).unwrap();
        let f = r.seek_near(k).unwrap().unwrap();
        // 0.5 k + 1.5 k² / 120 frames of the source have played
        let n = (0.5 * k as f64 + 1.5 * (k * k) as f64 / 120.0 + 1e-6).floor() as i32;
        for (x, y, want) in [(100, 60, RED), (500, 60, [40 + n; 3]), (100, 300, RED), (500, 300, BLUE)] {
            let shown = |d: &[u8], stride: usize| { let i = y * stride + x * 4; [d[i] as i32, d[i + 1] as i32, d[i + 2] as i32] };
            close(shown(&a, 640 * 4), want, 6);
            close(shown(&f.data, f.stride), want, 8);
        }
    }
}
