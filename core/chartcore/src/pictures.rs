//! Pictures the user chose for the dashboard: an Image tile's, and a dashboard's background.
//! Each is copied into a `pictures` folder beside the settings file, so the dashboard keeps it
//! when the file it came from (a USB drive, Downloads) goes. It's named by its content, so the
//! same picture chosen twice is kept once. The dashboard (a setting) names it.
//!
//! The file comes from anywhere: only PNG and JPEG, checked by their first bytes as well as their
//! name, and at most [`MOST_BYTES`]. Reading and copying are off the core's thread.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{SharedState, lock};

/// A picture larger than this isn't taken: a phone's photo is a few megabytes.
pub const MOST_BYTES: u64 = 25 * 1024 * 1024;

/// What the shell waits for after `picture_add`: the file it chose and the name it's kept
/// under in [`pictures_dir`] ("3f9a...c1.jpg").
#[derive(Debug, Clone, Serialize)]
pub struct PictureAdded {
    pub from: String,
    pub name: String,
}

/// The extensions offered in the app's own list of files.
pub fn is_picture_extension(e: &std::ffi::OsStr) -> bool {
    ["png", "jpg", "jpeg"]
        .iter()
        .any(|x| e.eq_ignore_ascii_case(x))
}

/// The folder pictures are kept in, beside the settings file; none without one.
pub fn pictures_dir(settings_path: Option<&Path>) -> Option<PathBuf> {
    Some(settings_path?.parent()?.join("pictures"))
}

/// What a file is from its first bytes: "png", "jpg", or none.
fn kind_of(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

/// FNV-1a, 64 bits: a name from the content (not for security; two different pictures with the
/// same name is a 1 in 2^64 chance).
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Copy `from` into `dir`, named by its content; its name there.
pub fn keep(from: &Path, dir: &Path) -> Result<String, String> {
    let file = std::fs::File::open(from).map_err(|_| "the file can't be opened".to_string())?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    if size > MOST_BYTES {
        return Err(format!(
            "it's larger than {} MB",
            MOST_BYTES / (1024 * 1024)
        ));
    }
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "the file can't be read".to_string())?;
    let kind = kind_of(&bytes).ok_or_else(|| "it isn't a PNG or JPEG picture".to_string())?;
    let name = format!("{:016x}.{kind}", fnv(&bytes));
    std::fs::create_dir_all(dir).map_err(|e| format!("it can't be kept ({e})"))?;
    let to = dir.join(&name);
    if !to.exists() {
        // Written whole beside it, then renamed: a power cut leaves no half picture.
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, &bytes)
            .and_then(|()| std::fs::rename(&part, &to))
            .map_err(|e| format!("it can't be kept ({e})"))?;
    }
    Ok(name)
}

/// The command: keep the picture at `path`, then say so in the state (or why not, in a notice).
pub fn add(shared: &SharedState, path: String) {
    let shared = std::sync::Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let dir = pictures_dir(lock(&shared).settings.path.as_deref());
        let result = match dir {
            None => Err("there's no settings folder".to_string()),
            Some(dir) => keep(Path::new(&path), &dir),
        };
        let mut s = lock(&shared);
        match result {
            Ok(name) => s.picture_added = Some(PictureAdded { from: path, name }),
            Err(why) => s.notice(format!("Couldn't use this picture: {why}.")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_kept_by_content_and_checked() {
        let dir = std::env::temp_dir().join(format!("ow-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nrest of it").unwrap();
        let kept = dir.join("kept");
        let name = keep(&png, &kept).unwrap();
        assert!(name.ends_with(".png") && name.len() == 20, "{name}");
        assert!(kept.join(&name).exists());
        // The same picture again: the same name, kept once.
        let copy = dir.join("copy of a.png");
        std::fs::copy(&png, &copy).unwrap();
        assert_eq!(keep(&copy, &kept).unwrap(), name);
        // Not a picture, whatever its name says.
        let fake = dir.join("fake.jpg");
        std::fs::write(&fake, b"<html>").unwrap();
        assert_eq!(
            keep(&fake, &kept).unwrap_err(),
            "it isn't a PNG or JPEG picture"
        );
        assert!(keep(&dir.join("none.png"), &kept).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
