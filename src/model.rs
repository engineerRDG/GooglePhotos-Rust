use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum Source { Local(PathBuf), Cloud(String) }

#[derive(Clone, Debug)]
pub struct Media {
    pub id: String,
    pub name: String,
    pub date: String,
    pub video: bool,
    pub folder: String,
    pub source: Source,
}

pub fn local_media(root: &std::path::Path) -> Vec<Media> {
    let mut items: Vec<(std::time::SystemTime, Media)> = walkdir::WalkDir::new(root)
        .follow_links(false).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let p = e.into_path();
            let ext = p.extension()?.to_str()?.to_ascii_lowercase();
            let video = matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v");
            if !video && !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp") { return None; }
            let modified = p.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            let name = p.file_name()?.to_string_lossy().into_owned();
            let folder = p.parent().and_then(|x| x.strip_prefix(root).ok()).map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let date = chrono::DateTime::<chrono::Local>::from(modified).format("%Y-%m-%dT%H:%M:%S").to_string();
            Some((modified, Media { id: p.to_string_lossy().into_owned(), name, date, folder: if folder.is_empty() { "Pasta principal".into() } else { folder }, video, source: Source::Local(p) }))
        }).take(100_000).collect();
    items.sort_by(|a,b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    items.into_iter().map(|(_,m)| m).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn local_scan_filters_extensions() {
        let p = std::env::temp_dir().join(format!("gp-native-test-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("a.JPG"), []).unwrap();
        std::fs::write(p.join("b.mp4"), []).unwrap();
        std::fs::write(p.join("c.txt"), []).unwrap();
        let v = local_media(&p); assert_eq!(v.len(), 2); assert_eq!(v.iter().filter(|m| m.video).count(), 1);
        std::fs::remove_dir_all(p).unwrap();
    }
}
