//! Export destinations: an export never replaces the document it was made from (also through a
//! hard link), a sprite sheet is a PNG with its frame map beside it, and Publish names and asks
//! about the files it writes one by one.

use crate::publish::{Control, Publisher, Status, plan};
use crate::{EngineError, Session};
use anicraft_doc::sample;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anicraft-destination-{name}-{}-{}", std::process::id(), crate::vfs::random_suffix()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn text(p: &Path) -> String {
    p.display().to_string()
}

/// The demo, saved as `walk.anicraft` in a fresh folder.
fn saved(name: &str) -> (Session, PathBuf) {
    let dir = temp(name);
    let mut s = Session::new(sample::demo());
    s.execute("file.save", &json!({"path": text(&dir.join("walk.anicraft"))})).unwrap();
    (s, dir)
}

#[test]
fn an_export_never_replaces_the_document_it_was_made_from() {
    let (mut s, dir) = saved("itself");
    let doc = dir.join("walk.anicraft");
    let before = std::fs::read(&doc).unwrap();
    let err = s.execute("file.export_png", &json!({"path": text(&doc), "confirm": true})).unwrap_err();
    assert!(matches!(err, EngineError::State(_)) && err.to_string().contains("walk.anicraft"), "{err}");
    assert_eq!(std::fs::read(&doc).unwrap(), before, "the document is untouched");
    // Beside the document, the export is an ordinary one.
    s.execute("file.export_png", &json!({"path": text(&dir.join("walk.png")), "scale": 0.1})).unwrap();
    assert!(dir.join("walk.png").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_hard_link_to_the_document_is_the_document() {
    let (mut s, dir) = saved("hardlink");
    let doc = dir.join("walk.anicraft");
    let before = std::fs::read(&doc).unwrap();
    std::fs::hard_link(&doc, dir.join("preview.png")).unwrap();
    let err = s.execute("file.export_png", &json!({"path": text(&dir.join("preview.png")), "confirm": true})).unwrap_err();
    assert!(matches!(err, EngineError::State(_)), "{err}");
    assert_eq!(std::fs::read(&doc).unwrap(), before, "the document is untouched");
    s.execute("publish.settings_set", &json!({"format": "png", "enabled": true, "output": "preview.png"})).unwrap();
    // Publish refuses the whole run when a format would write the document...
    let err = s.execute("file.publish", &json!({"formats": ["png"]})).unwrap_err();
    assert!(matches!(err, EngineError::State(_)), "{err}");
    // ...and a Publisher run (as the desktop runs it) fails only that format.
    let formats = [anicraft_doc::publish::PublishFormat::Png, anicraft_doc::publish::PublishFormat::Svg];
    let steps = plan(&s.doc, Some(doc.as_path()), Some(&formats[..])).unwrap();
    let mut job = Publisher::new(s.doc.clone(), Some(doc.clone()), steps, Arc::new(Control::default()));
    job.run_all();
    assert_eq!((job.report().count(Status::Failed), job.report().count(Status::Published)), (1, 1), "{:?}", job.report());
    assert_eq!(std::fs::read(&doc).unwrap(), before, "still the document");
    assert!(dir.join("walk.svg").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sprite_sheet_is_a_png_with_its_map_beside_it() {
    let (mut s, dir) = saved("sheet");
    let map = dir.join("sheet.json");
    std::fs::write(&map, b"keep").unwrap();
    // Named as the map, the sheet would replace its own frame map: refused before anything asks.
    let err = s.execute("file.export_sprite_sheet", &json!({"path": text(&map), "to": 2, "scale": 0.1})).unwrap_err();
    assert!(matches!(err, EngineError::Param(_)), "{err}");
    assert!(s.confirmation("file.export_sprite_sheet", &json!({"path": text(&map)})).is_none());
    assert_eq!(std::fs::read(&map).unwrap(), b"keep");
    assert!(!dir.join("sheet.png").exists());
    let err = s.execute("file.export_sprite_sheet", &json!({"path": text(&dir.join("sheet.gif")), "scale": 0.1})).unwrap_err();
    assert!(matches!(err, EngineError::Param(_)), "{err}");
    // A PNG works, and the map goes beside it.
    std::fs::remove_file(&map).unwrap();
    s.execute("file.export_sprite_sheet", &json!({"path": text(&dir.join("sheet.png")), "to": 2, "scale": 0.1})).unwrap();
    assert!(dir.join("sheet.png").is_file() && map.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_sprite_sheet_cannot_be_a_hard_link_of_its_map() {
    let (mut s, dir) = saved("sheetlink");
    let map = dir.join("sheet.json");
    std::fs::write(&map, b"keep").unwrap();
    std::fs::hard_link(&map, dir.join("sheet.png")).unwrap();
    let err = s.execute("file.export_sprite_sheet", &json!({"path": text(&dir.join("sheet.png")), "to": 2, "scale": 0.1, "confirm": true})).unwrap_err();
    assert!(matches!(err, EngineError::Param(_)), "{err}");
    assert_eq!(std::fs::read(&map).unwrap(), b"keep");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_formats_cannot_write_one_frame_file() {
    let mut doc = sample::demo();
    let p = Arc::make_mut(&mut doc.publish);
    p.png_sequence.enabled = true;
    p.png_sequence.output = "frames".into();
    p.png.enabled = true;
    p.png.output = "frames/frame_00001.png".into();
    let at = Some(Path::new("walk.anicraft"));
    let err = plan(&doc, at, None).unwrap_err();
    assert!(err.contains("frames/frame_00001.png"), "{err}");
    Arc::make_mut(&mut doc.publish).png.output = "frames/other.png".into();
    assert!(plan(&doc, at, None).is_ok(), "a file beside the frames is not one of them");
}

#[test]
fn publish_names_and_asks_about_each_frame_it_writes() {
    let (mut s, dir) = saved("frames");
    s.execute("publish.settings_set", &json!({"format": "png_sequence", "enabled": true, "scale": 0.1, "to": 0, "output": "frames"})).unwrap();
    let v = s.execute("file.publish", &json!({"formats": ["png_sequence"]})).unwrap();
    let files = v["files"].as_array().unwrap();
    assert!(files.len() == 1 && files[0].as_str().is_some_and(|f| f.ends_with("frame_00001.png")), "each frame is listed: {v}");
    // A file in the folder this session did not write, and the range grows over it.
    std::fs::write(dir.join("frames").join("frame_00002.png"), b"theirs").unwrap();
    s.execute("publish.settings_set", &json!({"format": "png_sequence", "to": 1})).unwrap();
    let err = s.execute("file.publish", &json!({"formats": ["png_sequence"]})).unwrap_err();
    assert!(matches!(err, EngineError::NeedsConfirmation(_)) && err.to_string().contains("frame_00002.png"), "{err}");
    assert!(!err.to_string().contains("frame_00001.png"), "the frame this session wrote is not asked about: {err}");
    assert_eq!(std::fs::read(dir.join("frames").join("frame_00002.png")).unwrap(), b"theirs");
    s.execute("file.publish", &json!({"formats": ["png_sequence"], "confirm": true})).unwrap();
    assert_ne!(std::fs::read(dir.join("frames").join("frame_00002.png")).unwrap(), b"theirs");
    // Publishing the same range again asks about nothing: both frames are its own.
    s.execute("file.publish", &json!({"formats": ["png_sequence"]})).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
