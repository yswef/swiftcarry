use std::path::Path;

pub fn is_junk(p: &Path) -> bool {
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    if name == "desktop.ini" || name == "thumbs.db" {
        return true;
    }
    matches!(
        p.extension().and_then(|s| s.to_str()).map(str::to_lowercase).as_deref(),
        Some("ico" | "jpg" | "jpeg" | "png")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_case_insensitively_but_keeps_other_files() {
        assert!(is_junk(Path::new("Desktop.INI")));
        assert!(is_junk(Path::new("image.JPEG")));
        assert!(!is_junk(Path::new("save.dat")));
    }
}
