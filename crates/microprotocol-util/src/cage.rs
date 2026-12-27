//! The seatbelt cage around a core: the shape every core shares.
//!
//! - **network:** the session proxy (`localhost:PORT`) and the toolbox's Unix
//!   socket, nothing else: the proxy decides which hosts the core reaches
//! - **home:** unreadable, but for home itself (path resolution), the
//!   socket's directory and what the caller names; the named paths' ancestors
//!   under home may be stat'ed (`realpath` walks them), not listed
//! - **writes:** denied, but for `/dev` and what the caller names
//! - **processes:** optionally, no exec but the core's own executable and no
//!   fork (a core that spawns nothing)
//!
//! Everything else is left at seatbelt's default (allowed): system libraries,
//! the time zone, the TLS trust store. The cage is about what a core can
//! reach. fx-microharness cages fx-microloop with it; fx-microclaude's cage for
//! Claude Code has the same shape.

use std::path::{Path, PathBuf};

/// the wrapper: `sandbox-exec -p PROFILE command...`
pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// a path filter in a profile rule
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    /// one path exactly
    Literal(String),
    /// a directory and everything under it
    Subpath(String),
    /// a POSIX regex over real paths (escape literal parts with `regex_escape`)
    Regex(String),
}

impl Filter {
    fn render(&self) -> String {
        match self {
            Filter::Literal(p) => format!("(literal \"{p}\")"),
            Filter::Subpath(p) => format!("(subpath \"{p}\")"),
            Filter::Regex(r) => format!("(regex #\"{r}\")"),
        }
    }

    fn path(&self) -> Option<&str> {
        match self {
            Filter::Literal(p) | Filter::Subpath(p) => Some(p),
            Filter::Regex(_) => None,
        }
    }
}

/// what one core may reach beyond the shared shape
#[derive(Debug, Clone, Default)]
pub struct Cage {
    /// the session proxy's port; None: no TCP at all
    pub proxy_port: Option<u16>,
    /// the toolbox's Unix socket (need not exist yet: its directory must)
    pub socket: PathBuf,
    /// readable under home, beyond home itself and the socket's directory
    pub reads: Vec<Filter>,
    /// writable, beyond `/dev`
    pub writes: Vec<Filter>,
    /// Some(executable): deny every exec but this one (sandbox-exec execs the
    /// core under the profile), and deny fork
    pub exec_only: Option<PathBuf>,
}

/// the canonical form of a path a profile names: seatbelt judges real paths
pub fn real(path: &Path) -> Result<String, String> {
    let resolved = std::fs::canonicalize(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()))?;
    let text = resolved.to_string_lossy().into_owned();
    if text.contains('"') || text.contains('\\') {
        return Err(format!("unsupported character in path {text}"));
    }
    Ok(text)
}

/// a path's real form when it may not exist yet: its directory resolved, its
/// name kept
pub fn real_in_dir(path: &Path) -> Result<String, String> {
    let dir = real(path.parent().unwrap_or(Path::new("/")))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if name.contains('"') || name.contains('\\') {
        return Err(format!("unsupported character in path {}", path.display()));
    }
    Ok(if name.is_empty() { dir } else { format!("{}/{name}", dir.trim_end_matches('/')) })
}

pub fn regex_escape(text: &str) -> String {
    text.chars().map(|c| if "\\.^$|?*+()[]{}".contains(c) { format!("\\{c}") } else { c.to_string() }).collect()
}

/// the directories strictly between `home` and `path` (both real)
fn ancestors_under(home: &str, path: &str) -> Vec<String> {
    let Some(rest) = path.strip_prefix(home).and_then(|r| r.strip_prefix('/')) else { return Vec::new() };
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    (1..parts.len()).map(|n| format!("{home}/{}", parts[..n].join("/"))).collect()
}

impl Cage {
    /// the profile for `sandbox-exec -p`
    pub fn profile(&self) -> Result<String, String> {
        let home = real(&crate::home_dir())?;
        let socket = real_in_dir(&self.socket)?;
        let socket_dir = real(self.socket.parent().unwrap_or(Path::new("/")))?;
        let mut reads = vec![Filter::Literal(home.clone()), Filter::Subpath(socket_dir)];
        reads.extend(self.reads.iter().cloned());
        let mut writes = vec![Filter::Subpath("/dev".into())];
        writes.extend(self.writes.iter().cloned());
        let mut ancestors: Vec<String> = reads.iter().chain(&writes).filter_map(Filter::path)
            .flat_map(|p| ancestors_under(&home, p)).collect();
        ancestors.sort();
        ancestors.dedup();
        let render = |filters: &[Filter]| filters.iter().map(Filter::render).collect::<Vec<_>>().join("\n  ");
        let network = match self.proxy_port {
            Some(port) => format!("(allow network-outbound (remote ip \"localhost:{port}\"))\n"),
            None => String::new(),
        };
        let metadata = if ancestors.is_empty() {
            String::new()
        } else {
            let rows: Vec<String> = ancestors.iter().map(|a| Filter::Literal(a.clone()).render()).collect();
            format!("(allow file-read-metadata\n  {}\n)\n", rows.join("\n  "))
        };
        let processes = match &self.exec_only {
            Some(exe) => format!("(deny process-fork)\n(deny process-exec*)\n(allow process-exec (literal \"{}\"))\n", real(exe)?),
            None => String::new(),
        };
        Ok(format!(
            "(version 1)\n(allow default)\n\
             (deny network*)\n{network}\
             (allow network-outbound (remote unix-socket (path-literal \"{socket}\")))\n\
             (deny file-read* (subpath \"{home}\"))\n(allow file-read*\n  {}\n)\n{metadata}\
             (deny file-write*)\n(allow file-write*\n  {}\n)\n{processes}",
            render(&reads), render(&writes)))
    }
}

#[cfg(test)]
mod tests;
