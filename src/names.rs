//! Names of files. Plain Rust, tested like `site.rs`.

use std::path::Path;

/// The last part of the name a server gave, so that no name leads out of the file's own folder.
pub fn file_name(given: &str) -> &str {
    Path::new(given).file_name().and_then(|name| name.to_str()).unwrap_or("download")
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn stays_in_its_folder() {
        for (given, kept) in [
            ("picture 1.png", "picture 1.png"),
            ("/etc/hosts", "hosts"),
            ("../../Library/notes.txt", "notes.txt"),
            ("a/..", "download"),
            ("..", "download"),
            ("/", "download"),
            ("", "download"),
        ] {
            assert_eq!(file_name(given), kept, "{given}");
        }
    }
}
