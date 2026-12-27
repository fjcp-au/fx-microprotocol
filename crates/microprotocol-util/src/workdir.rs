//! A conversation's working directory: a path relative to the microspace
//! root, kept in `meta.json` as `cwd` and sent as `cwd-changed`. One form for
//! every repo: `/`-separated, no `.` or `..` parts, no leading or trailing
//! `/`, and `.` for the root itself (docs/working-directory.md).

use std::path::{Component, Path, PathBuf};

/// the microspace root's working directory
pub const ROOT: &str = ".";
/// its key in `meta.json`
pub const META_KEY: &str = "cwd";

/// the canonical form of a relative path, `..` resolved lexically; `None`
/// when it is absolute or climbs above the root (confined to the microspace)
pub fn normalise(cwd: &str) -> Option<String> {
    if cwd.starts_with('/') || cwd.contains('\0') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in cwd.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(if parts.is_empty() { ROOT.into() } else { parts.join("/") })
}

/// a stored or received value, read leniently: absent, empty or not in the
/// form reads as the root (a hand-edited `meta.json` included)
pub fn or_root(cwd: Option<&str>) -> String {
    cwd.and_then(normalise).unwrap_or_else(|| ROOT.into())
}

/// an absolute directory as a working directory under `root`; `None` when it
/// is outside. Compared lexically, so canonicalise both paths or neither
/// (macOS's `/var` is `/private/var`, and a shell's `pwd` may be either)
pub fn relative(root: &Path, dir: &Path) -> Option<String> {
    let rest = dir.strip_prefix(root).ok()?;
    let parts = rest
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            Component::ParentDir => Some(".."),
            _ => Some("."),
        })
        .collect::<Option<Vec<&str>>>()?;
    normalise(&parts.join("/"))
}

/// the absolute directory a working directory names (one not in the form
/// names the root)
pub fn resolve(root: &Path, cwd: &str) -> PathBuf {
    match or_root(Some(cwd)).as_str() {
        ROOT => root.to_path_buf(),
        below => root.join(below),
    }
}

/// how the AI and the human are shown it: `$/` at the root, `$/docs/` below
pub fn shown(cwd: &str) -> String {
    match or_root(Some(cwd)).as_str() {
        ROOT => "$/".into(),
        below => format!("$/{below}/"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_gives_the_one_form() {
        for (given, form) in [
            (".", "."), ("", "."), ("./", "."), ("docs", "docs"), ("docs/", "docs"), ("./docs", "docs"),
            ("docs//fixtures/.", "docs/fixtures"), ("docs/../crates", "crates"), ("docs/..", "."),
            ("a/b/../../c/./d/", "c/d"),
        ] {
            assert_eq!(normalise(given).as_deref(), Some(form), "{given:?}");
        }
    }

    #[test]
    fn normalise_refuses_what_leaves_the_microspace() {
        for given in ["/", "/Users/me", "..", "../x", "docs/../..", "a/../../b", "a\0b"] {
            assert_eq!(normalise(given), None, "{given:?}");
        }
    }

    #[test]
    fn or_root_reads_missing_and_odd_values_as_the_root() {
        assert_eq!(or_root(None), ".");
        assert_eq!(or_root(Some("")), ".");
        assert_eq!(or_root(Some("../up")), ".");
        assert_eq!(or_root(Some("/abs")), ".");
        assert_eq!(or_root(Some("docs/")), "docs");
    }

    #[test]
    fn relative_maps_a_directory_under_the_root() {
        let root = Path::new("/ms");
        assert_eq!(relative(root, Path::new("/ms")).as_deref(), Some("."));
        assert_eq!(relative(root, Path::new("/ms/")).as_deref(), Some("."));
        assert_eq!(relative(root, Path::new("/ms/docs/fixtures")).as_deref(), Some("docs/fixtures"));
        assert_eq!(relative(root, Path::new("/ms/./docs")).as_deref(), Some("docs"));
        assert_eq!(relative(root, Path::new("/ms/docs/../crates")).as_deref(), Some("crates"));
    }

    #[test]
    fn relative_refuses_a_directory_outside_the_root() {
        let root = Path::new("/ms");
        assert_eq!(relative(root, Path::new("/")), None);
        assert_eq!(relative(root, Path::new("/msx")), None);
        assert_eq!(relative(root, Path::new("/other/ms")), None);
        assert_eq!(relative(root, Path::new("/ms/../other")), None);
        assert_eq!(relative(root, Path::new("/ms/docs/../..")), None);
    }

    #[test]
    #[cfg(unix)]
    fn relative_refuses_a_name_that_is_not_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let dir = Path::new("/ms").join(std::ffi::OsStr::from_bytes(b"bad\xff"));
        assert_eq!(relative(Path::new("/ms"), &dir), None);
    }

    #[test]
    fn resolve_and_shown_name_the_root_for_dot() {
        let root = Path::new("/ms");
        assert_eq!(resolve(root, "."), PathBuf::from("/ms"));
        assert_eq!(resolve(root, "docs/fixtures"), PathBuf::from("/ms/docs/fixtures"));
        assert_eq!(resolve(root, "../escape"), PathBuf::from("/ms"));
        assert_eq!(shown("."), "$/");
        assert_eq!(shown("docs"), "$/docs/");
        assert_eq!(shown("docs/fixtures/"), "$/docs/fixtures/");
        assert_eq!(META_KEY, "cwd");
    }
}
