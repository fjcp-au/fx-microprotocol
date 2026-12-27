//! The process table: every process with its parent and start time, and the walk below one
//!
//! - **Moved here** from fx-microtoolbox's `stop.rs` (093432), so the toolbox's shell stop and
//!   the harnesses' Red Alert stop share one walk
//! - **`start`** tells a reused pid from the process it replaced

use std::collections::{HashMap, HashSet};

/// one process: its id, its parent's and when it started (so a reused id is
/// told apart), as seconds and microseconds since the epoch
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Proc {
    pub pid: i32,
    pub ppid: i32,
    pub start: (u64, u64),
}

/// every process below `root` (not `root` itself), each once, however deep
pub fn descendants(procs: &[Proc], root: i32) -> Vec<Proc> {
    let mut children: HashMap<i32, Vec<&Proc>> = HashMap::new();
    for process in procs {
        children.entry(process.ppid).or_default().push(process);
    }
    let (mut found, mut seen, mut next) = (Vec::new(), HashSet::from([root]), vec![root]);
    while let Some(parent) = next.pop() {
        for child in children.get(&parent).into_iter().flatten() {
            if seen.insert(child.pid) {
                found.push(**child);
                next.push(child.pid);
            }
        }
    }
    found
}

/// the snapshot's processes still alive, as the same process (a pid with
/// another start time is a reused one, and is left alone)
pub fn still_alive(snapshot: &[Proc], now: &[Proc]) -> Vec<Proc> {
    let alive: HashSet<(i32, (u64, u64))> = now.iter().map(|process| (process.pid, process.start)).collect();
    snapshot
        .iter()
        .filter(|process| alive.contains(&(process.pid, process.start)))
        .copied()
        .collect()
}

/// every process on the machine
#[cfg(target_os = "macos")]
pub fn snapshot() -> Vec<Proc> {
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return Vec::new();
    }
    // room for processes started since the count
    let mut pids = vec![0i32; count as usize + 64];
    let bytes = unsafe {
        libc::proc_listallpids(
            pids.as_mut_ptr().cast(),
            (pids.len() * std::mem::size_of::<i32>()) as libc::c_int,
        )
    };
    if bytes <= 0 {
        return Vec::new();
    }
    pids.truncate(bytes as usize / std::mem::size_of::<i32>());
    pids.into_iter().filter(|pid| *pid > 0).filter_map(info).collect()
}

#[cfg(target_os = "macos")]
fn info(pid: i32) -> Option<Proc> {
    let mut bsd: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut bsd as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (got == size).then_some(Proc {
        pid,
        ppid: bsd.pbi_ppid as i32,
        start: (bsd.pbi_start_tvsec, bsd.pbi_start_tvusec),
    })
}

/// no snapshot off macOS: only the group kill applies there
#[cfg(not(target_os = "macos"))]
pub fn snapshot() -> Vec<Proc> {
    Vec::new()
}

#[cfg(test)]
mod tests;
