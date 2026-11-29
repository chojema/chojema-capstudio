//! Keeps a saved project's media inside its folder so the folder can be moved or shared as one unit.

use crate::render::{Kind, Media, Project};
use std::{
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
};

pub const MEDIA_DIR: &str = "media";

/// Entries backed by a file of their own (objects live in the project file; Camtasia placeholders have no file).
fn has_file(entry: &Media) -> bool {
    entry.kind != Kind::Object && entry.camtasia_stream.is_none()
}

/// Copies media from outside `folder` into `folder/media` and points the entries at the copies.
/// Returns the id and new path of every entry that moved.
pub fn collect(project: &mut Project, folder: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut copies: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut moved = Vec::new();
    for entry in &mut project.media {
        if !has_file(entry) || entry.missing || entry.path.starts_with(folder) {
            continue;
        }
        let target = match copies.get(&entry.path) {
            Some(target) => target.clone(),
            None => {
                let target = copy_in(&entry.path, &folder.join(MEDIA_DIR))?;
                copies.insert(entry.path.clone(), target.clone());
                target
            }
        };
        entry.path = target.clone();
        moved.push((entry.id.clone(), target));
    }
    Ok(moved)
}

/// Copies `source` into `dir` under a free name; a failed copy leaves no file under that name.
fn copy_in(source: &Path, dir: &Path) -> Result<PathBuf, String> {
    let error = |e: std::io::Error| format!("Could not copy {} into the project: {e}", source.display());
    fs::create_dir_all(dir).map_err(error)?;
    let name = source.file_name().ok_or("Invalid media file name.")?;
    let stem = Path::new(name).file_stem().unwrap_or(name).to_string_lossy();
    let extension = Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut target = dir.join(name);
    for n in 2.. {
        if !target.exists() {
            break;
        }
        target = dir.join(format!("{stem}-{n}{extension}"));
    }
    let partial = dir.join(format!(".{}.partial", target.file_name().unwrap().to_string_lossy()));
    let _ = fs::remove_file(&partial);
    let result = fs::copy(source, &partial).and_then(|_| fs::rename(&partial, &target));
    if let Err(e) = result {
        let _ = fs::remove_file(&partial);
        return Err(error(e));
    }
    Ok(target)
}

/// The project as written to disk: paths inside `folder` become relative with `/` separators,
/// so the folder opens wherever it is moved, on Windows or macOS.
pub fn portable(project: &Project, folder: &Path) -> Project {
    let mut saved = project.clone();
    for entry in saved.media.iter_mut().filter(|entry| has_file(entry)) {
        if let Ok(relative) = entry.path.strip_prefix(folder) {
            let parts: Vec<_> = relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
            entry.path = PathBuf::from(parts.join("/"));
        }
    }
    saved
}

/// Turns the relative paths written by `portable` back into paths under `folder`.
/// Paths that could leave the folder stay relative and fail validation.
pub fn resolve(project: &mut Project, folder: &Path) {
    for entry in project.media.iter_mut().filter(|entry| has_file(entry)) {
        let path = &entry.path;
        if path.is_relative() && path.components().next().is_some() && path.components().all(|part| matches!(part, Component::Normal(_))) {
            let mut absolute = folder.to_path_buf();
            absolute.extend(path.components());
            entry.path = absolute;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(media: serde_json::Value) -> Project {
        serde_json::from_value(serde_json::json!({
            "version": 1, "title": "", "size": "1080", "muted": [false], "media": media, "clips": []
        }))
        .unwrap()
    }

    fn entry(id: &str, path: &Path) -> serde_json::Value {
        serde_json::json!({ "id": id, "name": id, "path": path, "kind": "video", "frames": 30, "audio": false, "width": 2, "height": 2 })
    }

    #[test]
    fn collects_saves_relative_and_resolves() {
        let outside = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let a = outside.path().join("clip.mp4");
        let b = outside.path().join("other").join("clip.mp4");
        fs::create_dir_all(b.parent().unwrap()).unwrap();
        fs::write(&a, b"first").unwrap();
        fs::write(&b, b"second").unwrap();
        let inside = folder.join("take.mp4");
        fs::write(&inside, b"inside").unwrap();
        let mut project = project(serde_json::json!([
            entry("a", &a), entry("a2", &a), entry("b", &b), entry("in", &inside),
            { "id": "gone", "name": "gone", "path": outside.path().join("gone.mp4"), "kind": "video",
              "frames": 30, "audio": false, "width": 2, "height": 2, "missing": true }
        ]));

        let moved = collect(&mut project, folder).unwrap();
        let media = folder.join(MEDIA_DIR);
        // Same source copied once; a clashing name gets a suffix; files already inside and missing files stay.
        assert_eq!(moved, vec![
            ("a".into(), media.join("clip.mp4")), ("a2".into(), media.join("clip.mp4")), ("b".into(), media.join("clip-2.mp4")),
        ]);
        assert_eq!(fs::read(media.join("clip.mp4")).unwrap(), b"first");
        assert_eq!(fs::read(media.join("clip-2.mp4")).unwrap(), b"second");
        assert_eq!(fs::read_dir(&media).unwrap().count(), 2, "no partial files left");
        assert_eq!(project.media[3].path, inside);
        assert_eq!(project.media[4].path, outside.path().join("gone.mp4"));
        assert!(collect(&mut project, folder).unwrap().is_empty(), "saving again copies nothing");

        let saved = portable(&project, folder);
        let paths: Vec<_> = saved.media.iter().map(|m| m.path.to_string_lossy().into_owned()).collect();
        assert_eq!(&paths[..4], ["media/clip.mp4", "media/clip.mp4", "media/clip-2.mp4", "take.mp4"]);
        assert!(saved.media[4].path.is_absolute());

        // Moving the folder keeps the project working.
        let moved_folder = tempfile::tempdir().unwrap();
        let mut reopened: Project = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        resolve(&mut reopened, moved_folder.path());
        assert_eq!(reopened.media[2].path, moved_folder.path().join("media").join("clip-2.mp4"));
        assert_eq!(reopened.media[3].path, moved_folder.path().join("take.mp4"));
    }

    #[test]
    fn resolve_keeps_escaping_paths_relative() {
        let mut project = project(serde_json::json!([entry("x", Path::new("../secret.mp4"))]));
        resolve(&mut project, Path::new("/tmp/project"));
        assert!(project.media[0].path.is_relative());
    }
}
