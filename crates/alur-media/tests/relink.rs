use alur_media::probe::fingerprint;
use alur_media::relink::{copy_verified, locate, Wanted};
use std::fs;
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("alur-relink-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn file(p: &Path, seed: u8, len: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let data: Vec<u8> = (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect();
    fs::write(p, data).unwrap();
}

fn want(p: &Path) -> Wanted {
    let (fingerprint, size_bytes) = fingerprint(p).unwrap();
    Wanted {
        fingerprint,
        size_bytes,
        file_name: p.file_name().unwrap().to_string_lossy().into_owned(),
    }
}

#[test]
fn renamed_and_moved_files_are_found_by_content_only() {
    let d = dir("find");
    let (a, b, c) = (d.join("asal/A.mp4"), d.join("asal/B.mp4"), d.join("asal/C.mp4"));
    // A and B have the same size, so size alone cannot tell them apart
    file(&a, 1, 3_000_000);
    file(&b, 2, 3_000_000);
    file(&c, 3, 1000);
    let wanted = [want(&a), want(&b), want(&c)];
    let new = d.join("disk baru/kartu 1/nama lain.mp4");
    fs::create_dir_all(new.parent().unwrap()).unwrap();
    fs::rename(&a, &new).unwrap();
    fs::rename(&b, d.join("disk baru/B.mp4")).unwrap();
    // same name, other content: must be reported, never linked
    file(&d.join("disk baru/c.MP4"), 9, 1000);

    let r = locate(&d.join("disk baru"), &wanted, |_| true).unwrap();
    assert_eq!(r.found.len(), 2);
    assert_eq!(r.found[&wanted[0].fingerprint], new);
    assert_eq!(r.found[&wanted[1].fingerprint], d.join("disk baru/B.mp4"));
    assert_eq!(r.same_name_other_content, vec!["C.mp4".to_string()]);
    assert!(!r.cancelled);

    let r = locate(&d.join("disk baru"), &wanted, |_| false).unwrap();
    assert!(r.cancelled && r.found.is_empty());
    assert!(locate(&d.join("tidak ada"), &wanted, |_| true).is_err());
    fs::remove_dir_all(d).unwrap();
}

#[cfg(unix)]
#[test]
fn a_folder_link_that_points_back_does_not_loop() {
    let d = dir("loop");
    file(&d.join("x/a.mp4"), 1, 10);
    std::os::unix::fs::symlink(&d, d.join("x/balik")).unwrap();
    let w = Wanted {
        fingerprint: "none".into(),
        size_bytes: 1,
        file_name: "z".into(),
    };
    assert_eq!(locate(&d, &[w], |_| true).unwrap().files_seen, 1);
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn archive_copies_are_checked_and_never_overwrite_each_other() {
    let d = dir("copy");
    let (a, b) = (d.join("kartu1/C0001.MP4"), d.join("kartu2/c0001.mp4"));
    file(&a, 1, 5000);
    file(&b, 2, 5000);
    let out = d.join("media");
    fs::create_dir_all(&out).unwrap();
    let mut taken = vec![];
    let (fa, fb) = (want(&a).fingerprint, want(&b).fingerprint);
    assert_eq!(copy_verified(&a, &out, &fa, &mut taken).unwrap(), "C0001.MP4");
    let second = copy_verified(&b, &out, &fb, &mut taken).unwrap();
    assert_eq!(second, "c0001 (2).mp4");
    assert_eq!(fingerprint(&out.join(second)).unwrap().0, fb);
    // the file on disk is no longer the one that was imported
    assert!(copy_verified(&a, &out, &fb, &mut taken).is_err());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 2);
    fs::remove_dir_all(d).unwrap();
}
