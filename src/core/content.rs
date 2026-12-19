use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentEntry {
    pub id: String,
    pub name: String,
    pub brand: String,
    pub category: String,
    pub year: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub variants: Vec<String>,
    pub preview_path: Option<PathBuf>,
}

impl ContentEntry {
    fn from_folder(path: &Path, kind: ContentKind) -> Option<Self> {
        let folder_name = path.file_name()?.to_string_lossy().into_owned();
        let enabled = !folder_name.to_ascii_lowercase().ends_with("-off");
        let id = folder_name.trim_end_matches("-off").to_owned();
        let metadata_path = match kind {
            ContentKind::Car => path.join("ui").join("ui_car.json"),
            ContentKind::Track => path.join("ui").join("ui_track.json"),
        };
        let metadata = fs::read_to_string(metadata_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .unwrap_or(Value::Null);

        let name = string_field(&metadata, &["name", "display_name"])
            .unwrap_or_else(|| humanize(&id));
        let brand = string_field(&metadata, &["brand", "manufacturer"])
            .unwrap_or_default();
        let category = match kind {
            ContentKind::Car => string_field(&metadata, &["class", "class_name"])
                .unwrap_or_default(),
            ContentKind::Track => string_field(&metadata, &["country", "location"])
                .unwrap_or_default(),
        };
        let year = string_field(&metadata, &["year"]).unwrap_or_default();
        let variants = match kind {
            ContentKind::Car => child_directories(&path.join("skins")),
            ContentKind::Track => child_directories(path)
                .into_iter()
                .filter(|name| {
                    path.join(name).join("ui").join("ui_track.json").is_file()
                })
                .collect(),
        };

        let preview_path = preview_candidates(path, kind).into_iter().find(|candidate| candidate.is_file());

        Some(Self {
            id,
            name,
            brand,
            category,
            year,
            path: path.to_path_buf(),
            enabled,
            variants,
            preview_path,
        })
    }
}

#[derive(Clone, Copy)]
enum ContentKind {
    Car,
    Track,
}

pub fn scan_cars(root: &Path) -> Vec<ContentEntry> {
    scan(root, ContentKind::Car)
}

pub fn scan_tracks(root: &Path) -> Vec<ContentEntry> {
    scan(root, ContentKind::Track)
}

/// Enable or disable a car/track directory using Assetto Corsa's "-off" suffix.
/// The identifier must be one plain directory name; paths and traversal are rejected.
pub fn set_enabled(root: &Path, id: &str, enabled: bool) -> Result<(), String> {
    use std::path::Component;

    let mut components = Path::new(id).components();
    let valid_id = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && !id.trim().is_empty()
        && !id.eq(".")
        && !id.eq("..")
        && !id.to_ascii_lowercase().ends_with("-off");
    if !valid_id {
        return Err("Identificador de conteúdo inválido.".to_owned());
    }

    let active_path = root.join(id);
    let disabled_path = root.join(format!("{id}-off"));
    if active_path.exists() && disabled_path.exists() {
        return Err("Existem diretórios ativo e desativado com o mesmo identificador.".to_owned());
    }
    let (source, destination) = if enabled {
        if active_path.is_dir() {
            return Ok(());
        }
        if !disabled_path.is_dir() {
            return Err(format!("Conteúdo desativado não encontrado: {}", disabled_path.display()));
        }
        if active_path.exists() {
            return Err(format!("O destino já existe: {}", active_path.display()));
        }
        (&disabled_path, &active_path)
    } else {
        if disabled_path.is_dir() {
            return Ok(());
        }
        if !active_path.is_dir() {
            return Err(format!("Conteúdo ativo não encontrado: {}", active_path.display()));
        }
        if disabled_path.exists() {
            return Err(format!("O destino já existe: {}", disabled_path.display()));
        }
        (&active_path, &disabled_path)
    };

    std::fs::rename(source, destination)
        .map_err(|error| format!("Não foi possível renomear o diretório: {error}"))
}


fn scan(root: &Path, kind: ContentKind) -> Vec<ContentEntry> {
    let mut entries = fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| ContentEntry::from_folder(&entry.path(), kind))
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    entries
}


fn preview_candidates(path: &Path, kind: ContentKind) -> Vec<PathBuf> {
    let mut candidates = match kind {
        ContentKind::Car => vec![
            path.join("ui").join("preview.png"),
            path.join("ui").join("preview.jpg"),
            path.join("preview.png"),
            path.join("preview.jpg"),
            path.join("ui").join("badge.png"),
            path.join("logo.png"),
        ],
        ContentKind::Track => vec![
            path.join("ui").join("preview.png"),
            path.join("ui").join("preview.jpg"),
            path.join("preview.png"),
            path.join("preview.jpg"),
            path.join("ui").join("outline.png"),
            path.join("outline.png"),
        ],
    };
    candidates.dedup();
    candidates
}

fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value.get(*key).and_then(|field| match field {
            Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
    })
}

fn child_directories(path: &Path) -> Vec<String> {
    fs::read_dir(path)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && !name.ends_with("-off"))
        .collect()
}

fn humanize(id: &str) -> String {
    id.replace('_', " ")
        .replace('-', " ")
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("gc-content-test-{nonce}"));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn set_enabled_moves_content_between_active_and_disabled_names() {
        let temp = TestDirectory::new();
        let active = temp.0.join("sample_car");
        fs::create_dir_all(&active).unwrap();
        fs::write(active.join("data.acd"), b"car-data").unwrap();

        set_enabled(&temp.0, "sample_car", false).unwrap();
        let disabled = temp.0.join("sample_car-off");
        assert!(disabled.is_dir());
        assert_eq!(fs::read(disabled.join("data.acd")).unwrap(), b"car-data");

        set_enabled(&temp.0, "sample_car", true).unwrap();
        assert!(active.is_dir());
        assert!(!disabled.exists());
    }

    #[test]
    fn set_enabled_rejects_paths_and_conflicting_destinations() {
        let temp = TestDirectory::new();
        assert!(set_enabled(&temp.0, "../outside", false).is_err());
        assert!(set_enabled(&temp.0, "nested/car", false).is_err());
        assert!(set_enabled(&temp.0, "sample_car", false).is_err());

        fs::create_dir_all(temp.0.join("sample_car")).unwrap();
        fs::create_dir_all(temp.0.join("sample_car-off")).unwrap();
        assert!(set_enabled(&temp.0, "sample_car", false).is_err());
        assert!(set_enabled(&temp.0, "sample_car", true).is_err());
    }

    #[test]
    fn scans_car_metadata_and_skins() {
        let temp = TestDirectory::new();
        let car = temp.0.join("sample_car");
        fs::create_dir_all(car.join("ui")).unwrap();
        fs::create_dir_all(car.join("skins").join("Red")).unwrap();
        fs::write(
            car.join("ui").join("ui_car.json"),
            r#"{"name":"Sample GT","brand":"Example","class":"GT3","year":2024}"#,
        )
        .unwrap();

        let entries = scan_cars(&temp.0);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Sample GT");
        assert_eq!(entries[0].brand, "Example");
        assert_eq!(entries[0].variants, vec!["Red"]);
        assert!(entries[0].enabled);
    }

    #[test]
    fn discovers_preview_artwork_for_cars_and_tracks() {
        let temp = TestDirectory::new();
        let cars_root = temp.0.join("cars");
        let tracks_root = temp.0.join("tracks");
        let car = cars_root.join("preview_car");
        fs::create_dir_all(car.join("ui")).unwrap();
        fs::create_dir_all(car.join("skins").join("red")).unwrap();
        fs::write(car.join("ui").join("ui_car.json"), r#"{"name":"Preview Car"}"#).unwrap();
        fs::write(car.join("ui").join("preview.png"), b"preview").unwrap();

        let track = tracks_root.join("preview_track");
        fs::create_dir_all(track.join("ui")).unwrap();
        fs::write(track.join("ui").join("ui_track.json"), r#"{"name":"Preview Track"}"#).unwrap();
        fs::write(track.join("ui").join("preview.jpg"), b"preview").unwrap();

        let cars = scan_cars(&cars_root);
        let tracks = scan_tracks(&tracks_root);
        assert_eq!(cars[0].preview_path.as_deref(), Some(car.join("ui").join("preview.png").as_path()));
        assert_eq!(tracks[0].preview_path.as_deref(), Some(track.join("ui").join("preview.jpg").as_path()));
    }

    #[test]
    fn recognizes_disabled_content_and_track_layouts() {
        let temp = TestDirectory::new();
        let track = temp.0.join("sample_track-off");
        fs::create_dir_all(track.join("ui")).unwrap();
        fs::create_dir_all(track.join("layout_a").join("ui")).unwrap();
        fs::write(
            track.join("layout_a").join("ui").join("ui_track.json"),
            r#"{"name":"Layout A"}"#,
        )
        .unwrap();

        let entries = scan_tracks(&temp.0);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "sample_track");
        assert!(!entries[0].enabled);
        assert_eq!(entries[0].variants, vec!["layout_a"]);
    }

    #[test]
    fn tolerates_missing_or_invalid_metadata() {
        let temp = TestDirectory::new();
        fs::create_dir_all(temp.0.join("ks_barcelona")).unwrap();
        fs::create_dir_all(temp.0.join("broken")).unwrap();
        fs::write(temp.0.join("broken").join("ui_track.json"), "{").unwrap();

        let entries = scan_tracks(&temp.0);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "Broken");
        assert_eq!(entries[1].name, "Ks Barcelona");
    }
}
