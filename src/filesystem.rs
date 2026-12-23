//! Read-only access to the image folders.

use crate::matcher::Name;
use gpui::SharedString;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "cr2"];

pub struct ImageFile {
    pub path: PathBuf,
    pub name: SharedString,
    pub parsed: Name,
}

/// The images directly inside `folder`, sorted by name.
pub fn scan(folder: &Path) -> Result<Vec<ImageFile>, String> {
    let entries = fs::read_dir(folder).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => "Folder not found".to_owned(),
        io::ErrorKind::PermissionDenied => "No permission to read this folder".to_owned(),
        _ => format!("Cannot read this folder: {err}"),
    })?;
    let mut files: Vec<(String, ImageFile)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let extension = path.extension()?.to_str()?.to_lowercase();
            // Dot files include the `._photo.jpg` companions macOS leaves on shared drives.
            if name.starts_with('.') || !EXTENSIONS.contains(&extension.as_str()) {
                return None;
            }
            // Avoids a `stat` per file unless the entry is a link.
            let kind = entry.file_type().ok()?;
            if !(kind.is_file() || kind.is_symlink() && path.is_file()) {
                return None;
            }
            let parsed = Name::parse(&name);
            Some((name.to_lowercase(), ImageFile { path, name: name.into(), parsed }))
        })
        .collect();
    files.sort_by(|(a, x), (b, y)| a.cmp(b).then_with(|| x.path.cmp(&y.path)));
    Ok(files.into_iter().map(|(_, file)| file).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_images_in_name_order() {
        let folder =
            std::env::temp_dir().join(format!("image-compare-scan-{}", std::process::id()));
        fs::create_dir_all(folder.join("directory.jpg")).unwrap();
        assert!(scan(&folder).unwrap().is_empty());
        for name in ["b.PNG", "A.jpg", "c.webp", "notes.txt", "noextension", "._a.jpg"] {
            fs::write(folder.join(name), "").unwrap();
        }
        let names: Vec<_> = scan(&folder).unwrap().iter().map(|file| file.name.clone()).collect();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(names, ["A.jpg", "b.PNG", "c.webp"]);
        assert_eq!(scan(&folder).err().unwrap(), "Folder not found");
    }
}
