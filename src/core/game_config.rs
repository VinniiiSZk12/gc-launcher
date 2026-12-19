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

fn ini_value(source: &str, section: &str, key: &str) -> Option<String> {
    let mut current_section = String::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_owned();
            continue;
        }
        if !current_section.eq_ignore_ascii_case(section)
            || trimmed.is_empty()
            || trimmed.starts_with(';')
            || trimmed.starts_with('#')
        {
            continue;
        }
        if let Some((name, value)) = trimmed.split_once('=') {
            if name.trim().eq_ignore_ascii_case(key) {
                return Some(value.split(';').next().unwrap_or("").trim().to_owned());
            }
        }
    }
    None
}

fn parse_ini_u32(source: &str, section: &str, key: &str, default: u32) -> u32 {
    ini_value(source, section, key)
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(default)
}

fn parse_ini_bool(source: &str, section: &str, key: &str, default: bool) -> bool {
    match ini_value(source, section, key).as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("1" | "true" | "yes" | "on") => true,
        Some("0" | "false" | "no" | "off") => false,
        _ => default,
    }
}

fn parse_ini_percent(source: &str, key: &str, default: f32) -> f32 {
    ini_value(source, "LEVELS", key)
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite())
        .map(|value| (value.clamp(0.0, 2.0) * 100.0).round())
        .unwrap_or(default)
}

pub fn read_video_settings(profile: &Path) -> Result<Option<VideoSettings>, String> {
    let path = cfg_directory(profile).join("video.ini");
    if !path.is_file() {
        return Ok(None);
    }
    let source = fs::read_to_string(&path)
        .map_err(|error| format!("Não foi possível ler {}: {error}", path.display()))?;
    Ok(Some(VideoSettings {
        width: parse_ini_u32(&source, "VIDEO", "WIDTH", 1600).clamp(640, 7680),
        height: parse_ini_u32(&source, "VIDEO", "HEIGHT", 900).clamp(480, 4320),
        fullscreen: parse_ini_bool(&source, "VIDEO", "FULLSCREEN", false),
        vsync: parse_ini_bool(&source, "VIDEO", "VSYNC", true),
        anisotropic: parse_ini_u32(&source, "VIDEO", "ANISOTROPIC", 8),
        antialiasing: parse_ini_u32(&source, "VIDEO", "AASAMPLES", 4),
        shadow_map_size: parse_ini_u32(&source, "VIDEO", "SHADOW_MAP_SIZE", 2048),
        cubemap_size: parse_ini_u32(&source, "CUBEMAP", "SIZE", 512),
    }))
}

pub fn read_audio_settings(profile: &Path) -> Result<Option<AudioSettings>, String> {
    let path = cfg_directory(profile).join("audio.ini");
    if !path.is_file() {
        return Ok(None);
    }
    let source = fs::read_to_string(&path)
        .map_err(|error| format!("Não foi possível ler {}: {error}", path.display()))?;
    Ok(Some(AudioSettings {
        master: parse_ini_percent(&source, "MASTER", 80.0),
        engine: parse_ini_percent(&source, "ENGINE", 85.0),
        tyres: parse_ini_percent(&source, "TYRES", 75.0),
        environment: parse_ini_percent(&source, "WIND", 70.0),
        interface: parse_ini_percent(&source, "UISOUNDS", 65.0),
    }))
}

fn csp_config_candidates(root: &Path, profile: &Path, filename: &str) -> Result<[PathBuf; 2], String> {
    if !matches!(filename, "weather_fx.ini" | "rain_fx.ini") {
        return Err("Arquivo de configuração CSP não permitido.".to_owned());
    }
    Ok([
        cfg_directory(profile).join("extension").join(filename),
        root.join("extension").join("config").join(filename),
    ])
}

fn find_csp_config(root: &Path, profile: &Path, filename: &str) -> Result<PathBuf, String> {
    let candidates = csp_config_candidates(root, profile, filename)?;
    candidates.into_iter().find(|path| path.is_file())
        .ok_or_else(|| format!("{} não foi encontrado na configuração do usuário nem na instalação do jogo.", filename))
}

pub fn read_csp_enabled(root: &Path, profile: &Path, filename: &str) -> Result<Option<bool>, String> {
    let candidates = csp_config_candidates(root, profile, filename)?;
    let Some(path) = candidates.into_iter().find(|path| path.is_file()) else {
        return Ok(None);
    };
    let source = fs::read_to_string(&path)
        .map_err(|error| format!("Não foi possível ler {}: {error}", path.display()))?;
    let value = ini_value(&source, "BASIC", "ENABLED");
    Ok(value.map(|value| match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => false,
    }))
}

pub fn write_csp_enabled(root: &Path, profile: &Path, filename: &str, enabled: bool) -> Result<PathBuf, String> {
    let target = find_csp_config(root, profile, filename)?;
    let metadata = fs::symlink_metadata(&target)
        .map_err(|error| format!("Não foi possível verificar {}: {error}", target.display()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!("O arquivo {} não é um arquivo regular.", target.display()));
    }

    let backup = PathBuf::from(format!("{}.gc-backup", target.display()));
    let temporary = PathBuf::from(format!("{}.gc-tmp", target.display()));
    if !backup.exists() {
        fs::copy(&target, &backup)
            .map_err(|error| format!("Não foi possível preservar o original {}: {error}", target.display()))?;
    }
    let source = fs::read_to_string(&target)
        .map_err(|error| format!("Não foi possível ler {}: {error}", target.display()))?;
    let output = set_ini_value(&source, "BASIC", "ENABLED", if enabled { "1" } else { "0" });
    fs::write(&temporary, output.as_bytes())
        .map_err(|error| format!("Não foi possível gravar o arquivo temporário: {error}"))?;

    if let Err(error) = fs::remove_file(&target) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("Não foi possível substituir {}: {error}", target.display()));
    }
    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        let _ = fs::copy(&backup, &target);
        return Err(format!("Não foi possível finalizar {}: {error}", target.display()));
    }
    Ok(target)
}

pub fn has_csp_backup(root: &Path, profile: &Path, filename: &str) -> bool {
    csp_config_candidates(root, profile, filename)
        .map(|candidates| candidates.iter().any(|path| {
            PathBuf::from(format!("{}.gc-backup", path.display())).is_file()
        }))
        .unwrap_or(false)
}

pub fn restore_csp_backup(root: &Path, profile: &Path, filename: &str) -> Result<PathBuf, String> {
    let candidates = csp_config_candidates(root, profile, filename)?;
    let (target, backup) = candidates.into_iter().find_map(|path| {
        let backup = PathBuf::from(format!("{}.gc-backup", path.display()));
        backup.is_file().then_some((path, backup))
    }).ok_or_else(|| format!("Não existe backup do GC Launcher para {filename}."))?;

    if target.exists() {
        let metadata = fs::symlink_metadata(&target)
            .map_err(|error| format!("Não foi possível verificar {}: {error}", target.display()))?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(format!("O destino {} não é um arquivo regular.", target.display()));
        }
        fs::remove_file(&target)
            .map_err(|error| format!("Não foi possível remover a configuração atual: {error}"))?;
    }
    fs::rename(&backup, &target)
        .map_err(|error| format!("Não foi possível restaurar o backup original: {error}"))?;
    let _ = fs::remove_file(PathBuf::from(format!("{}.gc-tmp", target.display())));
    Ok(target)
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
    fn reads_existing_video_and_audio_configuration() {
        let temp = TestDirectory::new();
        let cfg = cfg_directory(&temp.0);
        fs::create_dir_all(&cfg).unwrap();
        fs::write(
            cfg.join("video.ini"),
            r#"[VIDEO]
WIDTH=2560
HEIGHT=1440
FULLSCREEN=1
VSYNC=0
ANISOTROPIC=16
AASAMPLES=8
SHADOW_MAP_SIZE=4096
[CUBEMAP]
SIZE=1024
"#,
        ).unwrap();
        fs::write(
            cfg.join("audio.ini"),
            r#"[LEVELS]
MASTER=1.0
ENGINE=0.9
TYRES=0.8
WIND=0.7
UISOUNDS=0.6
"#,
        ).unwrap();

        let video = read_video_settings(&temp.0).unwrap().unwrap();
        assert_eq!(video.width, 2560);
        assert_eq!(video.height, 1440);
        assert!(video.fullscreen);
        assert!(!video.vsync);
        assert_eq!(video.anisotropic, 16);
        assert_eq!(video.antialiasing, 8);
        assert_eq!(video.shadow_map_size, 4096);
        assert_eq!(video.cubemap_size, 1024);

        let audio = read_audio_settings(&temp.0).unwrap().unwrap();
        assert_eq!(audio.master, 100.0);
        assert_eq!(audio.engine, 90.0);
        assert_eq!(audio.tyres, 80.0);
        assert_eq!(audio.environment, 70.0);
        assert_eq!(audio.interface, 60.0);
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
    fn csp_weather_toggles_update_and_restore_user_override() {
        let temp = TestDirectory::new();
        let root = temp.0.join("game");
        let profile = temp.0.join("profile");
        let config = cfg_directory(&profile).join("extension");
        fs::create_dir_all(&config).unwrap();
        let target = config.join("weather_fx.ini");
        fs::write(&target, "[BASIC]\\nENABLED=1\\nCONTROLLER=sol\\n").unwrap();

        assert_eq!(read_csp_enabled(&root, &profile, "weather_fx.ini").unwrap(), Some(true));
        write_csp_enabled(&root, &profile, "weather_fx.ini", false).unwrap();
        let changed = fs::read_to_string(&target).unwrap();
        assert!(changed.contains("ENABLED=0"));
        assert!(changed.contains("CONTROLLER=sol"));
        assert!(has_csp_backup(&root, &profile, "weather_fx.ini"));

        restore_csp_backup(&root, &profile, "weather_fx.ini").unwrap();
        assert_eq!(fs::read_to_string(target).unwrap(), "[BASIC]\\nENABLED=1\\nCONTROLLER=sol\\n");
    }

    #[test]
    fn csp_writer_rejects_unknown_filenames_and_missing_files() {
        let temp = TestDirectory::new();
        let root = temp.0.join("game");
        let profile = temp.0.join("profile");
        assert!(write_csp_enabled(&root, &profile, "../weather_fx.ini", true).is_err());
        assert!(write_csp_enabled(&root, &profile, "weather_fx.ini", true).is_err());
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
