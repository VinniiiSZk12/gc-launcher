use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSettings {
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub anisotropic: u32,
    pub antialiasing: u32,
    pub shadow_map_size: u32,
    pub cubemap_size: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioSettings {
    pub master: f32,
    pub engine: f32,
    pub tyres: f32,
    pub environment: f32,
    pub interface: f32,
}

fn cfg_directory(profile: &Path) -> PathBuf {
    profile.join("Documents").join("Assetto Corsa").join("cfg")
}

pub fn user_profile_directory() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or_else(|| "O perfil do usuário do Windows/Wine não foi localizado.".to_owned())
}

fn set_ini_value(source: &str, section: &str, key: &str, value: &str) -> String {
    let mut lines = source.lines().map(str::to_owned).collect::<Vec<_>>();
    let mut current_section = String::new();
    let mut section_index = None;
    let mut key_index = None;

    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_owned();
            if section_index.is_none() && current_section.eq_ignore_ascii_case(section) {
                section_index = Some(index);
            }
            continue;
        }
        if current_section.eq_ignore_ascii_case(section)
            && !trimmed.starts_with(';')
            && !trimmed.starts_with('#')
        {
            if let Some((existing_key, _)) = trimmed.split_once('=') {
                if existing_key.trim().eq_ignore_ascii_case(key) {
                    key_index = Some(index);
                    break;
                }
            }
        }
    }

    if let Some(index) = key_index {
        lines[index] = format!("{key}={value}");
    } else if let Some(index) = section_index {
        lines.insert(index + 1, format!("{key}={value}"));
    } else {
        if !lines.is_empty() && !lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(format!("[{section}]"));
        lines.push(format!("{key}={value}"));
    }

    let mut result = lines.join("\n");
    result.push('\n');
    result
}

fn write_managed_ini(
    profile: &Path,
    filename: &str,
    changes: &[(&str, &str, String)],
) -> Result<PathBuf, String> {
    if !matches!(filename, "video.ini" | "audio.ini") {
        return Err("Arquivo de configuração não permitido.".to_owned());
    }

    let directory = cfg_directory(profile);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Não foi possível criar {}: {error}", directory.display()))?;

    let target = directory.join(filename);
    let backup = directory.join(format!("{filename}.gc-backup"));
    let generated_marker = directory.join(format!("{filename}.gc-generated"));
    let temporary = directory.join(format!("{filename}.gc-tmp"));

    if let Ok(metadata) = fs::symlink_metadata(&target) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(format!("O arquivo {} não é um arquivo regular.", target.display()));
        }
    }

    if target.is_file() && !backup.exists() {
        fs::copy(&target, &backup)
            .map_err(|error| format!("Não foi possível preservar o original {}: {error}", target.display()))?;
    } else if !target.exists() && !backup.exists() && !generated_marker.exists() {
        fs::write(&generated_marker, b"GC Launcher generated this configuration")
            .map_err(|error| format!("Não foi possível registrar a configuração gerada: {error}"))?;
    }

    let mut output = if target.is_file() {
        fs::read_to_string(&target)
            .map_err(|error| format!("Não foi possível ler {}: {error}", target.display()))?
    } else {
        String::new()
    };
    for (section, key, value) in changes {
        output = set_ini_value(&output, section, key, value);
    }

    fs::write(&temporary, output.as_bytes())
        .map_err(|error| format!("Não foi possível gravar o arquivo temporário: {error}"))?;

    if target.exists() {
        if let Err(error) = fs::remove_file(&target) {
            let _ = fs::remove_file(&temporary);
            return Err(format!("Não foi possível substituir {}: {error}", target.display()));
        }
    }

    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        if backup.is_file() {
            let _ = fs::copy(&backup, &target);
        } else if generated_marker.is_file() {
            let _ = fs::remove_file(&generated_marker);
        }
        return Err(format!("Não foi possível finalizar {}: {error}", target.display()));
    }

    Ok(target)
}

pub fn write_video_settings(profile: &Path, settings: &VideoSettings) -> Result<PathBuf, String> {
    if !(640..=7680).contains(&settings.width) || !(480..=4320).contains(&settings.height) {
        return Err("A resolução escolhida está fora do intervalo permitido.".to_owned());
    }
    if ![0, 2, 4, 8, 16].contains(&settings.anisotropic) {
        return Err("O nível de filtro anisotrópico é inválido.".to_owned());
    }
    if ![0, 2, 4, 8].contains(&settings.antialiasing) {
        return Err("O nível de antialiasing é inválido.".to_owned());
    }
    if ![0, 1024, 2048, 3072, 4096, 6144, 8192].contains(&settings.shadow_map_size) {
        return Err("A resolução de sombras é inválida.".to_owned());
    }
    if ![256, 512, 1024, 2048].contains(&settings.cubemap_size) {
        return Err("A resolução de reflexos é inválida.".to_owned());
    }

    let changes = [
        ("VIDEO", "WIDTH", settings.width.to_string()),
        ("VIDEO", "HEIGHT", settings.height.to_string()),
        ("VIDEO", "FULLSCREEN", u8::from(settings.fullscreen).to_string()),
        ("VIDEO", "VSYNC", u8::from(settings.vsync).to_string()),
        ("VIDEO", "ANISOTROPIC", settings.anisotropic.to_string()),
        ("VIDEO", "AASAMPLES", settings.antialiasing.to_string()),
        ("VIDEO", "SHADOW_MAP_SIZE", settings.shadow_map_size.to_string()),
        ("CUBEMAP", "SIZE", settings.cubemap_size.to_string()),
    ];
    write_managed_ini(profile, "video.ini", &changes)
}

pub fn write_audio_settings(profile: &Path, settings: &AudioSettings) -> Result<PathBuf, String> {
    let levels = [
        ("MASTER", settings.master),
        ("ENGINE", settings.engine),
        ("TYRES", settings.tyres),
        ("WIND", settings.environment),
        ("SURFACES", settings.environment),
        ("DIRT_BOTTOM", settings.environment),
        ("UISOUNDS", settings.interface),
    ];
    let mut changes = Vec::with_capacity(levels.len());
    for (key, value) in levels {
        if !value.is_finite() || !(0.0..=100.0).contains(&value) {
            return Err(format!("O nível de áudio {key} está fora do intervalo permitido."));
        }
        changes.push(("LEVELS", key, format!("{:.3}", value / 100.0)));
    }
    write_managed_ini(profile, "audio.ini", &changes)
}

pub fn has_backup(profile: &Path, filename: &str) -> bool {
    matches!(filename, "video.ini" | "audio.ini")
        && cfg_directory(profile).join(format!("{filename}.gc-backup")).is_file()
}

pub fn restore_backup(profile: &Path, filename: &str) -> Result<(), String> {
    if !matches!(filename, "video.ini" | "audio.ini") {
        return Err("Arquivo de configuração não permitido.".to_owned());
    }

    let directory = cfg_directory(profile);
    let target = directory.join(filename);
    let backup = directory.join(format!("{filename}.gc-backup"));
    let generated_marker = directory.join(format!("{filename}.gc-generated"));
    let temporary = directory.join(format!("{filename}.gc-tmp"));

    if backup.is_file() {
        if target.exists() {
            fs::remove_file(&target)
                .map_err(|error| format!("Não foi possível remover a configuração atual: {error}"))?;
        }
        fs::rename(&backup, &target)
            .map_err(|error| format!("Não foi possível restaurar o backup original: {error}"))?;
    } else if generated_marker.is_file() {
        if target.exists() {
            fs::remove_file(&target)
                .map_err(|error| format!("Não foi possível remover a configuração gerada: {error}"))?;
        }
    } else {
        return Err("Não existe backup do GC Launcher para este arquivo.".to_owned());
    }

    let _ = fs::remove_file(generated_marker);
    let _ = fs::remove_file(temporary);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("gc-game-config-{nonce}"));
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
    fn ini_updates_preserve_unknown_sections_and_comments() {
        let original = "; keep this comment\n[VIDEO]\nWIDTH=1280\nCUSTOM=keep\n[OTHER]\nVALUE=42\n";
        let changed = set_ini_value(original, "VIDEO", "WIDTH", "1920");
        assert!(changed.contains("; keep this comment"));
        assert!(changed.contains("WIDTH=1920"));
        assert!(changed.contains("CUSTOM=keep"));
        assert!(changed.contains("[OTHER]\nVALUE=42"));
    }

    #[test]
    fn video_settings_write_expected_values_and_preserve_backup() {
        let temp = TestDirectory::new();
        let cfg = cfg_directory(&temp.0);
        fs::create_dir_all(&cfg).unwrap();
        let target = cfg.join("video.ini");
        fs::write(&target, "[VIDEO]\nWIDTH=1280\nCUSTOM=preserve\n").unwrap();

        let settings = VideoSettings {
            width: 1920,
            height: 1080,
            fullscreen: false,
            vsync: true,
            anisotropic: 8,
            antialiasing: 4,
            shadow_map_size: 2048,
            cubemap_size: 512,
        };
        write_video_settings(&temp.0, &settings).unwrap();
        assert!(fs::read_to_string(&target).unwrap().contains("WIDTH=1920"));
        assert!(fs::read_to_string(&target).unwrap().contains("CUSTOM=preserve"));
        assert!(has_backup(&temp.0, "video.ini"));
        assert!(fs::read_to_string(cfg.join("video.ini.gc-backup")).unwrap().contains("WIDTH=1280"));

        restore_backup(&temp.0, "video.ini").unwrap();
        assert_eq!(fs::read_to_string(target).unwrap(), "[VIDEO]\nWIDTH=1280\nCUSTOM=preserve\n");
        assert!(!has_backup(&temp.0, "video.ini"));
    }

    #[test]
    fn audio_settings_create_file_and_can_be_removed_on_restore() {
        let temp = TestDirectory::new();
        let settings = AudioSettings {
            master: 80.0,
            engine: 85.0,
            tyres: 75.0,
            environment: 70.0,
            interface: 65.0,
        };
        let target = write_audio_settings(&temp.0, &settings).unwrap();
        let output = fs::read_to_string(target.clone()).unwrap();
        assert!(output.contains("[LEVELS]"));
        assert!(output.contains("MASTER=0.800"));
        assert!(output.contains("ENGINE=0.850"));
        assert!(output.contains("UISOUNDS=0.650"));
        restore_backup(&temp.0, "audio.ini").unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn rejects_invalid_video_and_audio_values() {
        let temp = TestDirectory::new();
        let video = VideoSettings {
            width: 100,
            height: 100,
            fullscreen: false,
            vsync: true,
            anisotropic: 3,
            antialiasing: 7,
            shadow_map_size: 999,
            cubemap_size: 512,
        };
        assert!(write_video_settings(&temp.0, &video).is_err());
        let audio = AudioSettings {
            master: f32::NAN,
            engine: 50.0,
            tyres: 50.0,
            environment: 50.0,
            interface: 50.0,
        };
        assert!(write_audio_settings(&temp.0, &audio).is_err());
    }
}
