use std::path::{Path, PathBuf};
use super::content;

#[derive(Clone, Debug)]
pub struct AcInstallation {
    pub root: PathBuf,
    pub executable: PathBuf,
    pub car_count: usize,
    pub track_count: usize,
    pub has_csp: bool,
    pub has_csp_manifest: bool,
    pub csp_version: Option<String>,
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

    // Detection must stay cheap: full metadata/skin indexing runs on a
    // background worker after the window is created.
    let car_count = count_directories(&cars_dir);
    let track_count = count_directories(&tracks_dir);

    Some(AcInstallation {
        root: path.to_path_buf(),
        executable,
        car_count,
        track_count,
        has_csp: path.join("dwrite.dll").is_file()
            || path.join("extension").join("config").is_dir(),
        has_csp_manifest: path.join("extension").join("config").join("data_manifest.ini").is_file(),
        csp_version: read_csp_version(path),
    })
}

fn count_directories(path: &Path) -> usize {
    std::fs::read_dir(path)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .count()
}

fn read_csp_version(root: &Path) -> Option<String> {
    let manifest = root.join("extension").join("config").join("data_manifest.ini");
    let contents = std::fs::read_to_string(manifest).ok()?;
    contents.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim().eq_ignore_ascii_case("SHADERS_PATCH") {
            let version = value.trim();
            if !version.is_empty() {
                return Some(version.to_owned());
            }
        }
        None
    })
}

/// Detect Assetto Corsa relative to the launcher's executable location.
pub fn detect() -> Option<AcInstallation> {
    let executable = std::env::current_exe().ok()?;
    let launcher_dir = executable.parent()?;

    if let Some(found) = looks_like_ac_root(launcher_dir) {
        return Some(found);
    }

    if let Some(parent) = launcher_dir.parent() {
        if let Some(found) = looks_like_ac_root(parent) {
            return Some(found);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_csp_version_from_manifest() {
        let temp = std::env::temp_dir().join(format!(
            "gc-csp-version-{}",
            std::process::id()
        ));
        let config = temp.join("extension").join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("data_manifest.ini"),
            "[VERSION]\nSHADERS_PATCH=0.2.11-preview1\n",
        )
        .unwrap();

        assert_eq!(
            read_csp_version(&temp).as_deref(),
            Some("0.2.11-preview1")
        );
        let _ = std::fs::remove_dir_all(temp);
    }

    #[test]
    fn disabled_directories_are_not_counted_as_active_content() {
        let temp = std::env::temp_dir().join(format!(
            "gc-root-count-{}",
            std::process::id()
        ));
        let cars = temp.join("content").join("cars");
        let tracks = temp.join("content").join("tracks");
        std::fs::create_dir_all(cars.join("active_car")).unwrap();
        std::fs::create_dir_all(cars.join("disabled_car-off")).unwrap();
        std::fs::create_dir_all(&tracks).unwrap();

        let found = content::scan_cars(&cars);
        assert_eq!(found.len(), 2);
        assert_eq!(found.iter().filter(|entry| entry.enabled).count(), 1);
        let _ = std::fs::remove_dir_all(temp);
    }
}
