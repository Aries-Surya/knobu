//! File Locksmith: find processes holding open handles on a file or directory via `/proc`.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLock {
    pub pid: i32,
    pub process: String,
    pub fd: String,
    pub path: String,
}

fn proc_name(pid_dir: &Path) -> String {
    fs::read_to_string(pid_dir.join("comm"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            pid_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
}

fn matches_target(fd_target: &str, resolved_target: &str, is_dir: bool) -> bool {
    if fd_target == resolved_target {
        return true;
    }
    is_dir && fd_target.starts_with(&format!("{}/", resolved_target.trim_end_matches('/')))
}

pub fn find_file_locks(target: &Path, proc_root: Option<&Path>) -> Vec<FileLock> {
    let root = proc_root.unwrap_or_else(|| Path::new("/proc"));
    let resolved = target
        .canonicalize()
        .unwrap_or_else(|_| target.to_path_buf())
        .to_string_lossy()
        .to_string();
    let is_dir = target.is_dir();

    let mut locks = Vec::new();
    let mut seen_pids = HashSet::new();

    let Ok(entries) = fs::read_dir(root) else {
        return locks;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        let pid_dir = entry.path();
        let Ok(fds) = fs::read_dir(pid_dir.join("fd")) else {
            continue;
        };
        for fd_entry in fds.flatten() {
            let Ok(link) = fs::read_link(fd_entry.path()) else {
                continue;
            };
            let link_str = link.to_string_lossy();
            if matches_target(&link_str, &resolved, is_dir) && seen_pids.insert(pid) {
                locks.push(FileLock {
                    pid,
                    process: proc_name(&pid_dir),
                    fd: fd_entry.file_name().to_string_lossy().to_string(),
                    path: link_str.to_string(),
                });
                break;
            }
        }
    }
    locks.sort_by(|a, b| a.process.to_lowercase().cmp(&b.process.to_lowercase()).then(a.pid.cmp(&b.pid)));
    locks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_and_child_paths() {
        assert!(matches_target("/tmp/a.txt", "/tmp/a.txt", false));
        assert!(!matches_target("/tmp/a.txt.bak", "/tmp/a.txt", false));
        assert!(matches_target("/tmp/dir/file", "/tmp/dir", true));
        assert!(!matches_target("/tmp/dir2/file", "/tmp/dir", true));
    }
}
