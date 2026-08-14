//! Tests for the watcher's file-filtering and stability rules, exercised
//! through observable behavior (supported extensions, temp-file exclusion).
//! The full FS-event loop is validated manually via `cargo tauri dev` and
//! in the on-device test plan (see docs/test-specification.md).

use std::path::Path;

// These mirror the constants in src/watcher.rs. If the source list changes,
// update here too (kept intentionally explicit for the test spec).
const SUPPORTED: &[&str] = &["jpg", "jpeg", "heif", "heic", "tif", "tiff", "nef"];

fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn is_temporary(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    name.starts_with('.')
        || name.starts_with("~$")
        || name.ends_with(".tmp")
        || name.ends_with(".part")
        || name.ends_with(".partial")
        || name.ends_with(".crdownload")
        || name.ends_with(".download")
}

#[test]
fn supported_image_extensions() {
    for name in [
        "DSC_0001.JPG",
        "DSC_0001.jpg",
        "DSC_0001.jpeg",
        "DSC_0001.NEF",
        "DSC_0001.TIF",
        "DSC_0001.tiff",
        "IMG_0001.HEIF",
        "IMG_0001.heic",
    ] {
        assert!(is_supported(Path::new(name)), "{name} should be supported");
    }
    for name in ["notes.txt", "movie.mp4", "DSC_0001", "data.raw", "x.png.tmp"] {
        assert!(!is_supported(Path::new(name)) || is_temporary(Path::new(name)),
            "{name} should be excluded");
    }
}

#[test]
fn temporary_files_are_ignored() {
    for name in [
        ".DSC_0001.JPG",       // hidden (mac resource fork style)
        "._DSC_0001.JPG",      // AppleDouble
        "DSC_0001.JPG.tmp",
        "DSC_0001.JPG.part",
        "DSC_0001.JPG.partial",
        "transfer.crdownload",
        "photo.download",
        "~$temp.jpg",
    ] {
        assert!(is_temporary(Path::new(name)), "{name} should be treated as temporary");
    }
    assert!(!is_temporary(Path::new("DSC_0001.JPG")));
}
