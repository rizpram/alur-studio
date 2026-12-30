//! Pictures in upright frames: what fills them, blurred backdrops, video
//! filmed upright on a phone, and exports that match the preview.

use alur_core::look::{Fit, Framing, Master, Place};
use alur_core::model::{new_id, Id, StreamKind};
use alur_core::render::{Layer, Placed, RenderPlan, VideoSegment};
use alur_core::time::Rational;
use alur_media::decode::VideoReader;
use alur_media::export::{export_with, ExportSettings, MediaRef, Options};
use alur_media::preview::{Preview, PreviewFrame, PreviewSource};
use alur_media::probe::probe;
use alur_media::proxy::{make_proxy, ProxyCodec};
use ffmpeg_next::format::Pixel;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("alur-vertical-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

fn ffmpeg(args: &[&str], out: &Path) {
    let ok = Command::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).arg(out).status().unwrap().success();
    assert!(ok, "{args:?}");
}

const RED: [i32; 3] = [200, 60, 40];
const GREEN: [i32; 3] = [40, 160, 80];
const BLUE: [i32; 3] = [40, 80, 180];
const GREY: [i32; 3] = [128, 128, 128];

/// Four parts: red and green above, blue and grey below.
fn quarters(w: u32, h: u32, out: &Path) {
    let c = |hex: &str| format!("color=0x{hex}:s={}x{}:r=25:d=1,format=gbrp", w / 2, h / 2);
    let g = format!(
        "{}[a];{}[b];{}[c];{}[d];[a][b]hstack[t];[c][d]hstack[u];[t][u]vstack,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
        c("c83c28"), c("28a050"), c("2850b4"), c("808080")
    );
    ffmpeg(&["-f", "lavfi", "-i", &g, "-c:v", "libx264", "-crf", "8", "-colorspace", "bt709"], out);
}

fn at(f: &PreviewFrame, x: f64, y: f64) -> [i32; 3] {
    let i = ((y * f.height as f64) as usize * f.width as usize + (x * f.width as f64) as usize) * 4;
    [f.rgba[i] as i32, f.rgba[i + 1] as i32, f.rgba[i + 2] as i32]
}

#[track_caller]
fn close(a: [i32; 3], b: [i32; 3], tol: i32) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() <= tol), "{a:?} is not {b:?}");
}

fn plan(id: Id, size: (u32, u32), framing: Framing) -> RenderPlan {
    let layer = Layer { asset_id: id, source_in: Rational::ZERO, speed: Rational::int(1), speed_keys: vec![], grades: vec![], places: vec![], fades: vec![], framing, chroma: None };
    RenderPlan {
        frame_rate: Rational::int(25),
        size,
        total_frames: 5,
        video: vec![VideoSegment { start_frame: 0, frames: 5, layers: vec![layer] }],
        audio: vec![],
        texts: vec![],
        see_through: Default::default(),
        tracks: vec![],
        master: Master::default(),
    }
}

fn preview(id: Id, path: &Path, short: u32) -> Preview {
    let mut p = Preview::following(short);
    p.set_source(id, PreviewSource { path: path.into(), fps: Rational::int(25) });
    p
}

const TALL: (u32, u32) = (1080, 1920);
const fn fill(x: f32, y: f32) -> Framing {
    Framing { fit: Fit::Fill, x, y }
}

#[test]
fn preview_takes_the_shape_of_the_sequence() {
    let sizes = [(1920, 1080), TALL, (1080, 1080), (1080, 1350)].map(|s| Preview::size_for(720, s));
    assert_eq!(sizes, [(1280, 720), (720, 1280), (720, 720), (720, 900)]);
}

#[test]
fn a_wide_picture_fills_an_upright_frame_at_the_chosen_position() {
    let d = dir("fill");
    let src = d.0.join("a.mp4");
    quarters(640, 360, &src);
    let id = new_id();
    for short in [90, 180, 540] {
        let mut pv = preview(id, &src, short);
        for (x, top, low) in [(0.0, RED, BLUE), (1.0, GREEN, GREY)] {
            let f = pv.frame(&plan(id, TALL, fill(x, 0.5)), 1).unwrap();
            assert_eq!((f.width, f.height), Preview::size_for(short, TALL));
            for px in [0.0, 0.5, 0.999] {
                close(at(&f, px, 0.0), top, 6);
                close(at(&f, px, 0.999), low, 6);
            }
        }
        // in the middle both halves show
        let f = pv.frame(&plan(id, TALL, fill(0.5, 0.5)), 1).unwrap();
        close(at(&f, 0.2, 0.2), RED, 6);
        close(at(&f, 0.8, 0.2), GREEN, 6);
        // whole: bars above and below, as before
        let f = pv.frame(&plan(id, TALL, Framing::default()), 1).unwrap();
        close(at(&f, 0.5, 0.1), [0; 3], 0);
        close(at(&f, 0.2, 0.45), RED, 6);
    }
}

#[test]
fn moving_a_filled_picture_shows_more_of_it_and_crop_counts_from_the_frame() {
    let d = dir("place");
    let src = d.0.join("a.mp4");
    quarters(640, 360, &src);
    let id = new_id();
    let mut pv = preview(id, &src, 180);
    let mut p = plan(id, TALL, fill(0.5, 0.5));
    let mut with = |place, frame| {
        let mut s = Placed::still(place);
        s.frame = frame;
        p.video[0].layers[0].places = vec![s];
        pv.frame(&p, 1).unwrap()
    };
    // half a frame to the left: only the right half of the picture is left
    let f = with(Place { x: -0.5, ..Place::default() }, false);
    close(at(&f, 0.05, 0.2), GREEN, 6);
    close(at(&f, 0.95, 0.2), GREEN, 6);
    // cut a quarter off the left of what shows
    let f = with(Place { crop: [0.25, 0.0, 0.0, 0.0], ..Place::default() }, false);
    close(at(&f, 0.2, 0.2), [0; 3], 0);
    close(at(&f, 0.3, 0.2), RED, 6);
    // a compound made smaller keeps the shape of the frame
    let f = with(Place { scale: 0.5, ..Place::default() }, true);
    close(at(&f, 0.2, 0.5), [0; 3], 0);
    close(at(&f, 0.3, 0.3), RED, 6);
    close(at(&f, 0.7, 0.3), GREEN, 6);
}

#[test]
fn a_blurred_backdrop_fills_the_bars_softly() {
    let d = dir("blur");
    let src = d.0.join("a.mp4");
    quarters(640, 360, &src);
    let id = new_id();
    let blur = plan(id, TALL, Framing::of(Fit::Blur));
    let f = preview(id, &src, 360).frame(&blur, 1).unwrap();
    // the picture itself is untouched
    close(at(&f, 0.2, 0.45), RED, 6);
    close(at(&f, 0.8, 0.55), GREY, 6);
    // darker colours of the picture above and below it
    close(at(&f, 0.02, 0.05), RED.map(|v| v * 7 / 10), 14);
    close(at(&f, 0.98, 0.95), GREY.map(|v| v * 7 / 10), 14);
    // no hard edge between them in the backdrop
    let row: Vec<i32> = (0..100).map(|i| at(&f, i as f64 / 100.0, 0.1)[0]).collect();
    assert!(row.windows(2).all(|w| (w[0] - w[1]).abs() <= 10), "{row:?}");
    // the size of the preview does not change how soft it is
    let g = preview(id, &src, 180).frame(&blur, 1).unwrap();
    for (x, y) in [(0.3, 0.1), (0.5, 0.1), (0.6, 0.9), (0.4, 0.2)] {
        close(at(&f, x, y), at(&g, x, y), 8);
    }
    // half faded in: half of all of it, also where picture and backdrop meet
    let mut p = blur.clone();
    p.video[0].layers[0].places = vec![Placed::still(Place { opacity: 0.5, ..Place::default() })];
    let h = preview(id, &src, 360).frame(&p, 1).unwrap();
    for (x, y) in [(0.2, 0.45), (0.1, 0.1)] {
        close(at(&h, x, y), at(&f, x, y).map(|v| v / 2), 3);
    }
}

/// A phone held upright: stored lying down with a note to turn it.
fn phone(d: &Path, turn: &str) -> PathBuf {
    let (flat, out) = (d.join("flat.mp4"), d.join(format!("phone{turn}.mp4")));
    if !flat.exists() {
        quarters(640, 360, &flat);
    }
    ffmpeg(&["-display_rotation", turn, "-i", flat.to_str().unwrap(), "-c", "copy"], &out);
    out
}

#[test]
fn phone_video_stands_upright_in_original_and_proxy() {
    let d = dir("phone");
    // what each turn puts in the upper left and upper right corner
    for (turn, size, left, right) in [("90", (360, 640), GREEN, GREY), ("-90", (360, 640), BLUE, RED), ("180", (640, 360), GREY, BLUE)] {
        let src = phone(&d.0, turn);
        let a = probe(&src).unwrap();
        assert_eq!(a.stream(StreamKind::Video).unwrap().shown_size(), size, "{turn}");
        assert_eq!(VideoReader::open(&src, 16, 16, Pixel::RGBA, 1).unwrap().source_size(), size);
        let proxy = make_proxy(&src, &d.0, ProxyCodec::Mjpeg, 180, 1.0).unwrap().path;
        let small = VideoReader::open(&proxy, 16, 16, Pixel::RGBA, 1).unwrap().source_size();
        assert_eq!(small, (size.0 / 2, size.1 / 2), "the short side counts");
        let id = new_id();
        for path in [&src, &proxy] {
            let f = preview(id, path, 180).frame(&plan(id, size, Framing::default()), 1).unwrap();
            assert_eq!((f.width, f.height), (size.0 / 2, size.1 / 2));
            close(at(&f, 0.1, 0.1), left, 8);
            close(at(&f, 0.9, 0.1), right, 8);
        }
    }
}

#[test]
fn an_upright_export_looks_like_the_preview() {
    let d = dir("export");
    let wide = d.0.join("wide.mp4");
    quarters(640, 360, &wide);
    let tall = phone(&d.0, "90");
    let (a, b) = (new_id(), new_id());
    let paths = HashMap::from([(a, wide), (b, tall)]);
    let one = |id, framing, start_frame| VideoSegment { start_frame, ..plan(id, TALL, framing).video.remove(0) };
    let mut p = plan(a, TALL, fill(0.0, 0.5));
    p.video = vec![one(a, fill(0.2, 0.5), 0), one(a, Framing::of(Fit::Blur), 5), one(b, fill(0.5, 0.5), 10), one(a, fill(0.9, 0.5), 15)];
    p.total_frames = 20;
    let media = paths.iter().map(|(id, path)| (*id, MediaRef { path: path.clone(), fps: Rational::int(25) })).collect();
    let out = d.0.join("out.mp4");
    let s = ExportSettings { width: 540, height: 960, ..ExportSettings::h264_1080p() };
    export_with(&p, &media, &s, &out, Options { range: None, aspect: 9.0 / 16.0, pos: (0.5, 0.5), lut_dir: PathBuf::new(), target_lufs: None, progress: &mut |_| true }).unwrap();
    let mut pv = Preview::following(180);
    for (id, path) in &paths {
        pv.set_source(*id, PreviewSource { path: path.clone(), fps: Rational::int(25) });
    }
    let mut r = VideoReader::open(&out, 180, 320, Pixel::RGBA, 1).unwrap();
    assert_eq!(r.source_size(), (540, 960));
    for k in [2, 7, 12, 17] {
        let f = pv.frame(&p, k).unwrap();
        let e = r.seek_frame(k).unwrap();
        let rows = e.data.chunks(e.stride).take(320).flat_map(|r| &r[..720]);
        let off: u64 = rows.zip(&f.rgba).map(|(x, y)| x.abs_diff(*y) as u64).sum();
        let mean = off as f64 / (180.0 * 320.0 * 3.0);
        println!("frame {k} is {mean:.2} off on average");
        // The colours go through YUV and back several times, and each build of
        // swscale rounds its own way: 1.0 to 1.7 of 255 on x86, 2.1 on Apple
        // silicon. A picture framed or coloured wrongly is far above 3.
        assert!(mean < 3.0, "frame {k} is {mean:.2} off on average");
    }
}
