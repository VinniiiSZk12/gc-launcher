use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AcInstallation {
    pub root: PathBuf,
    pub executable: PathBuf,
    pub car_count: usize,
    pub track_count: usize,
    pub has_csp: bool,
}

fn looks_like_ac_root(path: &Path) -> Option<AcInstallation> {
    let executable = ["acs.exe", "acs_pro.exe"]
        .iter()
        .map(|name| path.join(name))
        .find(|candidate| candidate.is_file())?;

    let cars_dir = path.join("content").join("cars");
    let tracks_dir = path.join("content").join("tracks");

    if !cars_dir.is_dir() || !tracks_dir.is_dir() {
        return None;
    }

    Some(AcInstallation {
        root: path.to_path_buf(),
        executable,
        car_count: count_directories(&cars_dir),
        track_count: count_directories(&tracks_dir),
        has_csp: path.join("dwrite.dll").is_file()
            || path.join("extension").join("config").is_dir(),
    })
}

fn count_directories(path: &Path) -> usize {
    std::fs::read_dir(path)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .count()
}

/// Detect Assetto Corsa relative to the launcher's executable location.
pub fn detect() -> Option<AcInstallation> {
    let executable = std::env::current_exe().ok()?;
    let launcher_dir = executable.parent()?;

    // Preferred layout: GCLauncher.exe directly inside the AC root.
    if let Some(found) = looks_like_ac_root(launcher_dir) {
        return Some(found);
    }

    // Also tolerate one wrapper directory level.
    if let Some(parent) = launcher_dir.parent() {
        if let Some(found) = looks_like_ac_root(parent) {
            return Some(found);
        }
    }

    None
}
