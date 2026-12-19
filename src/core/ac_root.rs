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
    pub has_pure: bool,
    pub has_sol: bool,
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
        has_pure: has_weather_package(path, "pure"),
        has_sol: has_weather_package(path, "sol"),
    })
}

fn has_weather_package(root: &Path, package: &str) -> bool {
    let parents = [
        root.join("content").join("weather"),
        root.join("extension").join("weather"),
        root.join("extension").join("weather-controllers"),
        root.join("extension").join("config"),
        root.join("extension").join("config").join("weather_fx"),
    ];

    parents.iter().any(|parent| {
        std::fs::read_dir(parent)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .any(|entry| {
                entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
                    && entry.file_name().to_string_lossy().eq_ignore_ascii_case(package)
            })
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
    fn detects_pure_and_sol_only_in_known_weather_package_locations() {
        let temp = std::env::temp_dir().join(format!(
            "gc-weather-packages-{}",
            std::process::id()
        ));
        let pure = temp.join("extension").join("weather-controllers").join("Pure");
        let sol = temp.join("content").join("weather").join("sOL");
        std::fs::create_dir_all(&pure).unwrap();
        std::fs::create_dir_all(&sol).unwrap();

        assert!(has_weather_package(&temp, "pure"));
        assert!(has_weather_package(&temp, "Sol"));
        assert!(!has_weather_package(&temp, "other-weather"));
        let _ = std::fs::remove_dir_all(temp);
    }

    #[test]
    fn does_not_detect_weather_packages_from_unrelated_files() {
        let temp = std::env::temp_dir().join(format!(
            "gc-weather-package-false-positive-{}",
            std::process::id()
        ));
        let config = temp.join("extension").join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("pure.ini"), "enabled=1").unwrap();

        assert!(!has_weather_package(&temp, "pure"));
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
