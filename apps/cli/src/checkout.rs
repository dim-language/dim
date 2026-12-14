use crate::sources::Checkout;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Local<'a> {
    folder: &'a Path,
    lines: HashMap<PathBuf, usize>,
}

impl<'a> Local<'a> {
    pub fn new(folder: &'a Path) -> Self {
        Self {
            folder,
            lines: HashMap::new(),
        }
    }
}

impl Checkout for Local<'_> {
    fn find(&mut self, repo: &str) -> Option<PathBuf> {
        git_checkout(self.folder, repo)
    }

    fn inspect(&mut self, path: &Path, count_lines: bool) -> Result<Option<usize>, String> {
        if let Some(&n) = self.lines.get(path) {
            return Ok(Some(n));
        }
        let meta = fs::metadata(path).map_err(|e| format!("is inaccessible: {e}"))?;
        if !count_lines {
            return Ok(None);
        }
        if meta.is_dir() {
            return Err("is a folder, but `line` is set".into());
        }
        let text = fs::read_to_string(path).map_err(|e| format!("can't be read: {e}"))?;
        let n = text.lines().count();
        self.lines.insert(path.to_owned(), n);
        Ok(Some(n))
    }
}

/// Folder teratas repo git tempat file utama berada, kalau salah satu remote-nya menunjuk ke `repo`.
fn git_checkout(folder: &Path, repo: &str) -> Option<PathBuf> {
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let git = |args: &[&str]| {
        let out = Command::new("git").arg("-C").arg(folder).args(args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let remotes = git(&["config", "--get-regexp", r"^remote\..*\.url$"])?;
    let wanted = repo_key(repo);
    remotes
        .lines()
        .filter_map(|line| line.split_once(' '))
        .any(|(_, url)| repo_key(url) == wanted)
        .then(|| git(&["rev-parse", "--show-toplevel"]))
        .flatten()
        .map(|top| PathBuf::from(top.trim()))
}

/// Bentuk pembanding URL repo: `https://github.com/acme/shop.git` dan `git@github.com:acme/shop` sama-sama
/// menjadi `github.com/acme/shop`.
fn repo_key(url: &str) -> String {
    let url = url.trim();
    let (rest, scp) = match url.split_once("://") {
        Some((_, rest)) => (rest, false),
        None => (url, true),
    };
    let rest = rest
        .split_once('@')
        .map_or(rest, |(user, host)| if user.contains('/') { rest } else { host });
    let rest = if scp {
        rest.replacen(':', "/", 1)
    } else {
        rest.to_string()
    };
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    rest.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_urls_compare_across_forms() {
        let key = "github.com/acme/shop";
        for url in [
            "https://github.com/acme/shop",
            "https://github.com/acme/shop.git",
            "https://github.com/Acme/Shop/",
            "git@github.com:acme/shop.git",
            "ssh://git@github.com/acme/shop",
            "https://user@github.com/acme/shop",
        ] {
            assert_eq!(repo_key(url), key, "{url}");
        }
        assert_ne!(repo_key("https://github.com/acme/shop-web"), key);
    }
}
