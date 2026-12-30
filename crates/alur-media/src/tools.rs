//! Where the `ffmpeg` and `ffprobe` programs come from. An installed app
//! carries its own copies next to its executable; a developer build uses the
//! ones on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;

fn beside(dir: Option<&Path>, name: &str) -> Option<PathBuf> {
    let p = dir?.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    p.is_file().then_some(p)
}

/// The program that `command` starts, for reports.
pub fn path(name: &str) -> PathBuf {
    let exe = std::env::current_exe().ok();
    beside(exe.as_deref().and_then(Path::parent), name).unwrap_or_else(|| name.into())
}

/// Start one of FFmpeg's programs, without a console window on Windows.
pub fn command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(path(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_copy_comes_before_path() {
        let dir = std::env::temp_dir().join(format!("alur-tools-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(beside(Some(&dir), "ffmpeg"), None);
        let own = dir.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&own, b"").unwrap();
        assert_eq!(beside(Some(&dir), "ffmpeg"), Some(own));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
