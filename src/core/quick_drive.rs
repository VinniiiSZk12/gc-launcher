use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub struct Opponent {
    pub car_id: String,
    pub skin_id: String,
    pub setup: String,
    pub driver_name: String,
    pub nationality: String,
    pub ai_level: f32,
    pub aggression: f32,
    pub ballast: f32,
    pub restrictor: f32,
}

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub session: usize,
    pub car_id: String,
    pub skin_id: String,
    pub player_driver_name: String,
    pub player_nationality: String,
    pub player_setup: String,
    pub track_id: String,
    pub track_layout: String,
    pub laps: u32,
    pub duration_minutes: f32,
    pub weekend_practice_minutes: f32,
    pub weekend_qualifying_minutes: f32,
    pub ai_level: f32,
    pub penalties: bool,
    pub jump_start_penalty: String,
    pub starting_position: u32,
    pub random_starting_position: bool,
    pub start_from: String,
    pub player_ballast: f32,
    pub player_restrictor: f32,
    pub time_hours: f32,
    pub time_multiplier: f32,
    pub ambient_temperature: f32,
    pub road_temperature: f32,
    pub custom_road_temperature: bool,
    pub wind_speed_min: f32,
    pub wind_speed_max: f32,
    pub wind_direction: f32,
    pub weather: String,
    pub track_state: String,
    pub track_session_start: f32,
    pub track_session_transfer: f32,
    pub track_randomness: f32,
    pub track_lap_gain: f32,
    pub ghost_car: bool,
    pub record_ghost: bool,
    pub ghost_advantage: f32,
    pub abs: u8,
    pub traction_control: u8,
    pub auto_clutch: bool,
    pub fuel: bool,
    pub tyre_wear: bool,
    pub damage: bool,
    pub damage_multiplier: f32,
    pub tyre_blankets: bool,
    pub use_unpacked_data: bool,
    pub controls_preset: String,
    pub extended_physics: bool,
    pub ideal_line: bool,
    pub auto_blip: bool,
    pub stability_control: f32,
    pub auto_brake: bool,
    pub auto_shifter: bool,
    pub slipstream: bool,
    pub opponents: Vec<Opponent>,
}

fn id_value(value: &str, fallback: &str) -> String {
    let cleaned = value.trim().chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
        .take(80).collect::<String>();
    if cleaned.is_empty() { fallback.to_owned() } else { cleaned }
}

pub fn safe_content_id(value: &str) -> String {
    let cleaned = id_value(value, "");
    if cleaned == "." || cleaned == ".." || cleaned != value { String::new() } else { cleaned }
}

fn text_value(value: &str, max: usize) -> String {
    value.chars().filter(|ch| !ch.is_control() && !matches!(ch, '[' | ']' | '='))
        .take(max).collect::<String>()
}

fn setup_value(value: &str) -> String {
    value.chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '[' | ']' | '=' | '/' | '\\' | ':'))
        .take(80)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn number(value: f32, min: f32, max: f32) -> String {
    if value.is_finite() { format!("{:.2}", value.clamp(min, max)) } else { format!("{:.2}", min) }
}

pub fn render_assists_ini(config: &SessionConfig) -> String {
    format!(
        "[ASSISTS]\nIDEAL_LINE={}\nAUTO_BLIP={}\nSTABILITY_CONTROL={}\nAUTO_BRAKE={}\nAUTO_SHIFTER={}\nABS={}\nTRACTION_CONTROL={}\nAUTO_CLUTCH={}\nVISUALDAMAGE={}\nDAMAGE={}\nFUEL_RATE={}\nTYRE_WEAR={}\nTYRE_BLANKETS={}\nSLIPSTREAM={}\n",
        u8::from(config.ideal_line),
        u8::from(config.auto_blip),
        config.stability_control.clamp(0.0, 100.0).round() as u8,
        u8::from(config.auto_brake),
        u8::from(config.auto_shifter),
        config.abs.min(2),
        config.traction_control.min(2),
        u8::from(config.auto_clutch),
        u8::from(config.damage),
        if config.damage { number(config.damage_multiplier, 0.0, 1000.0) } else { "0".to_owned() },
        if config.fuel { 1 } else { 0 },
        if config.tyre_wear { 1 } else { 0 },
        u8::from(config.tyre_blankets),
        u8::from(config.slipstream)
    )
}

fn weather_id(value: &str) -> String {
    match value {
        "Clear" | "3_clear" => "3_clear".into(),
        "Few clouds" | "Mid clear" | "4_mid_clear" => "4_mid_clear".into(),
        "Heavy clouds" | "5_heavy_clouds" => "5_heavy_clouds".into(),
        "Light rain" | "6_light_rain" => "6_light_rain".into(),
        "Thunderstorm" | "8_thunderstorm" => "8_thunderstorm".into(),
        custom => {
            let identifier = setup_value(custom);
            if identifier.is_empty() { "3_clear".into() } else { identifier }
        },
    }
}

pub fn track_properties(value: &str) -> (u8, u32, u32, u32, u32) {
    match value {
        "Dusty" => (0, 86, 50, 1, 30),
        "Old" => (1, 89, 80, 3, 50),
        "Slow" => (2, 96, 80, 1, 300),
        "Green" => (3, 95, 90, 2, 132),
        "Fast" => (4, 98, 80, 2, 700),
        _ => (5, 100, 100, 0, 1),
    }
}

fn road_temperature(seconds: f32, ambient: f32) -> f32 {
    let time = (seconds / 3600.0 - 7.0) * 0.04167;
    ambient * (1.0 + 5.33332 * (1.0 - time)
        * (((-6.0 * time).exp() * (6.0 * time).sin()) + 0.25)
        * (0.9 * time).sin())
}

fn start_id(value: &str, session: usize) -> &'static str {
    if session == 3 { "HOTLAP_START" }
    else if value == "Starting grid" { "START" }
    else { "PIT" }
}

fn jump_start_id(value: &str) -> u8 {
    match value {
        "Pits" => 1,
        "Drive-through" => 2,
        _ => 0,
    }
}

fn session_section(name: &str, session_type: u8, duration: f32, spawn: &str) -> String {
    format!(
        "[SESSION_0]\nNAME={}\nTYPE={}\nDURATION_MINUTES={}\nSPAWN_SET={}\n",
        text_value(name, 48), session_type, number(duration, 0.0, 720.0), spawn
    )
}

pub fn render_race_ini(config: &SessionConfig) -> Result<String, String> {
    if config.car_id.trim().is_empty() { return Err("Selecione um carro válido.".into()); }
    if config.track_id.trim().is_empty() { return Err("Selecione uma pista válida.".into()); }
    if config.opponents.len() > 29 { return Err("O grid não pode ter mais de 29 adversários.".into()); }

    let car = id_value(&config.car_id, "");
    let skin = id_value(&config.skin_id, "default");
    let track = id_value(&config.track_id, "");
    let layout = if config.track_layout.trim().is_empty() { String::new() } else { id_value(&config.track_layout, "") };
    let time = if config.time_hours.is_finite() { config.time_hours.rem_euclid(24.0) } else { 14.0 };
    let seconds = time * 3600.0;
    let sun_angle = 16.0 * (seconds - 46800.0) / 3600.0;
    let ambient = if config.ambient_temperature.is_finite() { config.ambient_temperature.clamp(0.0, 40.0) } else { 22.0 };
    let road = if config.custom_road_temperature {
        if config.road_temperature.is_finite() { config.road_temperature.clamp(0.0, 60.0) } else { ambient }
    } else {
        road_temperature(seconds, ambient).clamp(ambient, 60.0)
    };
    let mut generated_opponents = if matches!(config.session, 0 | 1 | 2 | 4 | 6 | 8) {
        config.opponents.clone()
    } else {
        Vec::new()
    };
    if config.session == 6 && generated_opponents.is_empty() {
        generated_opponents.push(Opponent {
            car_id: car.clone(),
            skin_id: skin.clone(),
            setup: String::new(),
            driver_name: "Bot".into(),
            nationality: String::new(),
            ai_level: 100.0,
            aggression: 0.0,
            ballast: 0.0,
            restrictor: 0.0,
        });
    }
    let opponents = generated_opponents.as_slice();
    let mut output = String::new();

    writeln!(output, "[HEADER]\nVERSION=2").unwrap();
    writeln!(output, "\n[RACE]\nTRACK={}\nCONFIG_TRACK={}\nMODEL={}\nMODEL_CONFIG=\nSKIN={}\nCARS={}\nAI_LEVEL={}\nFIXED_SETUP=0\nPENALTIES={}\nJUMP_START_PENALTY={}\nRACE_LAPS={}\nDRIFT_MODE={}",
        track, layout, car, skin, opponents.len() + 1,
        number(if config.session == 6 { 100.0 } else { config.ai_level }, 0.0, 100.0),
        u8::from(config.penalties || config.session == 6),
        if config.session == 6 { 0 } else { jump_start_id(&config.jump_start_penalty) },
        config.laps.clamp(1, 100), u8::from(config.session == 5)).unwrap();

    writeln!(output, "\n[REMOTE]\nACTIVE=0\nSERVER_IP=\nSERVER_PORT=\nNAME=\nTEAM=\nGUID=\nREQUESTED_CAR=\nPASSWORD=").unwrap();
    let player_name = text_value(&config.player_driver_name, 48);
    let player_nationality = text_value(&config.player_nationality, 32);
    let player_nation_code = player_nationality.chars().take(3).collect::<String>().to_ascii_uppercase();
    writeln!(output, "\n[CAR_0]\nMODEL=-\nMODEL_CONFIG=\nSKIN={}\nSETUP={}\nBALLAST={}\nRESTRICTOR={}\nDRIVER_NAME={}\nNATIONALITY={}\nNATION_CODE={}",
        skin, setup_value(&config.player_setup),
        number(config.player_ballast, 0.0, 200.0), number(config.player_restrictor, 0.0, 100.0),
        player_name, player_nationality, player_nation_code).unwrap();

    for (index, opponent) in opponents.iter().enumerate() {
        let model = id_value(&opponent.car_id, &car);
        let opponent_skin = id_value(&opponent.skin_id, "default");
        let opponent_setup = setup_value(&opponent.setup);
        let driver = text_value(&opponent.driver_name, 48);
        let nationality = text_value(&opponent.nationality, 32);
        writeln!(output, "\n[CAR_{}]\nMODEL={}\nMODEL_CONFIG=\nSKIN={}\nSETUP={}\nAI_LEVEL={}\nAI_AGGRESSION={}\nDRIVER_NAME={}\nBALLAST={}\nRESTRICTOR={}\nNATIONALITY={}\nNATION_CODE={}",
            index + 1, model, opponent_skin, opponent_setup, number(opponent.ai_level, 0.0, 100.0),
            number(opponent.aggression, 0.0, 100.0), driver,
            number(opponent.ballast, 0.0, 200.0), number(opponent.restrictor, 0.0, 100.0),
            nationality, nationality.chars().take(3).collect::<String>().to_ascii_uppercase()).unwrap();
    }

    let session = match config.session {
        1 => session_section("Qualifying", 2, config.duration_minutes, start_id(&config.start_from, 1)),
        2 => {
            let mut value = session_section("Race", 3, 0.0, "START");
            value.push_str(&format!("LAPS={}\nSTARTING_POSITION={}\n", config.laps.clamp(1, 100),
                if config.random_starting_position { 0 } else { config.starting_position.clamp(1, (opponents.len() + 1).max(1) as u32) }));
            value
        },
        3 => {
            let mut value = session_section("Hotlap", 4, 0.0, "HOTLAP_START");
            write!(value, "[GHOST_CAR]\nRECORDING={}\nPLAYING={}\nSECONDS_ADVANTAGE={}\nLOAD={}\nFILE=\nENABLED=0\n",
                u8::from(config.record_ghost), u8::from(config.ghost_car), number(config.ghost_advantage, 0.0, 5.0),
                u8::from(config.record_ghost || config.ghost_car)).unwrap();
            value
        },
        4 => {
            let mut value = session_section("Track Day", 2, config.duration_minutes, "PIT");
            value.push_str("__SPEED_LIMIT=0\n");
            value
        },
        5 => session_section("Drift Session", 6, config.duration_minutes, "PIT"),
        6 => format!("[SESSION_0]\nNAME=Drag Race\nTYPE=7\nSPAWN_SET=START\nMATCHES=10\n"),
        7 => session_section("Time Attack", 5, config.duration_minutes, "START"),
        8 => {
            let mut value = session_section("Practice", 1, config.weekend_practice_minutes, "PIT");
            value.push_str(&format!("\n[SESSION_1]\nNAME=Qualifying\nTYPE=2\nDURATION_MINUTES={}\nSPAWN_SET=PIT\n",
                number(config.weekend_qualifying_minutes, 1.0, 180.0)));
            value.push_str(&format!("\n[SESSION_2]\nNAME=Race\nTYPE=3\nDURATION_MINUTES=0\nSPAWN_SET=START\nLAPS={}\nSTARTING_POSITION={}\n",
                config.laps.clamp(1, 100), if config.random_starting_position { 0 } else { config.starting_position.clamp(1, (opponents.len() + 1).max(1) as u32) }));
            value
        },
        _ => session_section("Practice", 1, config.duration_minutes, start_id(&config.start_from, 0)),
    };
    output.push_str("\n");
    output.push_str(&session);

    if config.session != 3 {
        writeln!(output, "\n[GHOST_CAR]\nRECORDING=0\nPLAYING=0\nSECONDS_ADVANTAGE=0\nLOAD=0\nFILE=\nENABLED=0").unwrap();
    }
    writeln!(output, "\n[LIGHTING]\nSUN_ANGLE={:.2}\nTIME_MULT={}\nCLOUD_SPEED=0.2",
        sun_angle, number(config.time_multiplier, 0.1, 60.0)).unwrap();
    let (virtual_laps, max_laps, starting_laps) = if matches!(config.session, 0 | 1 | 2 | 4 | 8) {
        (10, 30, 0)
    } else {
        (10, 1, 1)
    };
    writeln!(output, "\n[GROOVE]\nVIRTUAL_LAPS={}\nMAX_LAPS={}\nSTARTING_LAPS={}",
        virtual_laps, max_laps, starting_laps).unwrap();
    let (preset, _, _, _, _) = track_properties(&config.track_state);
    writeln!(output, "\n[DYNAMIC_TRACK]\nPRESET={}\nSESSION_START={}\nSESSION_TRANSFER={}\nRANDOMNESS={}\nLAP_GAIN={}",
        preset,
        number(config.track_session_start, 0.0, 100.0),
        number(config.track_session_transfer, 0.0, 100.0),
        number(config.track_randomness, 0.0, 10.0),
        number(config.track_lap_gain, 0.0, 1000.0)).unwrap();
    writeln!(output, "\n[LAP_INVALIDATOR]\nALLOWED_TYRES_OUT=-1").unwrap();
    writeln!(output, "\n[TEMPERATURE]\nAMBIENT={:.0}\nROAD={:.0}", ambient, road).unwrap();
    writeln!(output, "\n[WEATHER]\nNAME={}", weather_id(&config.weather)).unwrap();
    writeln!(output, "\n[WIND]\nSPEED_KMH_MIN={}\nSPEED_KMH_MAX={}\nDIRECTION_DEG={}",
        number(config.wind_speed_min, 0.0, 35.0),
        number(config.wind_speed_max.max(config.wind_speed_min), 0.0, 35.0),
        number(config.wind_direction, 0.0, 360.0)).unwrap();
    writeln!(output, "\n[OPTIONS]\nUSE_MPH=0").unwrap();

    Ok(output)
}


#[derive(Clone, Debug)]
pub struct CarDataRestore {
    backups: Vec<(std::path::PathBuf, std::path::PathBuf)>,
}

impl CarDataRestore {
    pub fn restore(mut self) -> Result<(), String> {
        use std::fs;
        let mut errors = Vec::new();
        for (original, backup) in self.backups.drain(..).rev() {
            let backup_metadata = match fs::symlink_metadata(&backup) {
                Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => metadata,
                Ok(_) => {
                    errors.push(format!("Backup inválido preservado: {}", backup.display()));
                    continue;
                }
                Err(_) => continue,
            };
            let _ = backup_metadata;
            if let Ok(metadata) = fs::symlink_metadata(&original) {
                if !metadata.is_file() || metadata.file_type().is_symlink() {
                    errors.push(format!("Destino inválido; backup preservado: {}", original.display()));
                    continue;
                }
                if let Err(error) = fs::remove_file(&original) {
                    errors.push(format!("Não foi possível liberar {}: {error}", original.display()));
                    continue;
                }
            }
            if let Err(error) = fs::rename(&backup, &original) {
                errors.push(format!("Não foi possível restaurar {}: {error}", original.display()));
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
    }
}

pub fn unpacked_data_restore_available(root: &std::path::Path) -> bool {
    let cars = root.join("content").join("cars");
    std::fs::read_dir(cars).ok().into_iter().flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .any(|entry| {
            let path = entry.path();
            path.join("data.acd.gc-backup").is_file()
                || path.join("data").join("car.ini.gc-backup").is_file()
        })
}

pub fn restore_unpacked_data_for_root(root: &std::path::Path) -> Result<usize, String> {
    use std::fs;
    let canonical_root = root.canonicalize()
        .map_err(|error| format!("Não foi possível validar a instalação: {error}"))?;
    let cars = root.join("content").join("cars");
    let entries = fs::read_dir(&cars)
        .map_err(|error| format!("Não foi possível ler a biblioteca de carros: {error}"))?;
    let mut restored = 0usize;
    let mut errors = Vec::new();

    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) { continue; }
        let Ok(canonical_car) = path.canonicalize() else { continue; };
        if !canonical_car.starts_with(&canonical_root) { continue; }
        let car_name = path.file_name().map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "car".to_owned());
        let backups = [
            (path.join("data.acd.gc-backup"), path.join("data.acd"), false),
            (path.join("data").join("car.ini.gc-backup"), path.join("data").join("car.ini"), true),
        ];
        let mut restored_car = false;
        for (backup, original, replace_existing) in backups {
            let backup_metadata = match fs::symlink_metadata(&backup) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if backup_metadata.file_type().is_symlink() || !backup_metadata.is_file() {
                errors.push(format!("{} possui um backup inválido; ele foi preservado.", car_name));
                continue;
            }
            if let Ok(metadata) = fs::symlink_metadata(&original) {
                if !replace_existing || !metadata.is_file() || metadata.file_type().is_symlink() {
                    errors.push(format!("{} já possui um arquivo de destino; o backup foi preservado.", original.display()));
                    continue;
                }
                if let Err(error) = fs::remove_file(&original) {
                    errors.push(format!("Não foi possível liberar {}: {error}", original.display()));
                    continue;
                }
            }
            match fs::rename(&backup, &original) {
                Ok(()) => restored_car = true,
                Err(error) => errors.push(format!("{}: {error}", original.display())),
            }
        }
        if restored_car { restored += 1; }
    }

    if errors.is_empty() { Ok(restored) } else { Err(errors.join("; ")) }
}

pub fn prepare_unpacked_data(root: &std::path::Path, config: &SessionConfig) -> Result<Option<CarDataRestore>, String> {
    use std::fs;
    if !config.use_unpacked_data && !config.extended_physics { return Ok(None); }
    if config.extended_physics && !csp_is_active(root) {
        return Err("Extended physics exige o Custom Shaders Patch ativo.".into());
    }
    let canonical_root = root.canonicalize()
        .map_err(|error| format!("Não foi possível validar a pasta do Assetto Corsa: {error}"))?;
    let mut car_ids = vec![config.car_id.clone()];
    car_ids.extend(config.opponents.iter().map(|opponent| opponent.car_id.clone()));
    car_ids.sort();
    car_ids.dedup();
    let mut restore = CarDataRestore { backups: Vec::new() };

    for car_id in &car_ids {
        let safe_id = id_value(car_id, "");
        if safe_id.is_empty() || safe_id != car_id.as_str() || safe_id == "." || safe_id == ".." {
            let _ = restore.restore();
            return Err(format!("Identificador de carro inválido: {car_id}"));
        }
        let car_directory = root.join("content").join("cars").join(&safe_id);
        let Ok(canonical_car) = car_directory.canonicalize() else { continue; };
        if !canonical_car.starts_with(&canonical_root) {
            let _ = restore.restore();
            return Err(format!("A pasta do carro {} aponta para fora da instalação.", safe_id));
        }
        let unpacked = car_directory.join("data");
        let archive = car_directory.join("data.acd");
        let backup = car_directory.join("data.acd.gc-backup");
        let apply_custom_data = config.use_unpacked_data;
        let apply_extended_physics = config.extended_physics && safe_id == config.car_id;
        if !apply_custom_data && !apply_extended_physics { continue; }
        if !unpacked.is_dir() {
            if apply_extended_physics {
                let _ = restore.restore();
                return Err(format!("Extended physics exige dados descompactados para {}. Descompacte os dados do carro primeiro.", safe_id));
            }
            continue;
        }
        if !archive.is_file() { continue; }
        let unpacked_metadata = match fs::symlink_metadata(&unpacked) {
            Ok(metadata) => metadata,
            Err(error) => {
                let _ = restore.restore();
                return Err(format!("Não foi possível verificar os dados de {}: {error}", safe_id));
            }
        };
        let archive_metadata = match fs::symlink_metadata(&archive) {
            Ok(metadata) => metadata,
            Err(error) => {
                let _ = restore.restore();
                return Err(format!("Não foi possível verificar data.acd de {}: {error}", safe_id));
            }
        };
        if unpacked_metadata.file_type().is_symlink() || archive_metadata.file_type().is_symlink() {
            let _ = restore.restore();
            return Err(format!("Dados simbólicos não são aceitos para o carro {}.", safe_id));
        }
        let canonical_data = match unpacked.canonicalize() {
            Ok(path) => path,
            Err(error) => {
                let _ = restore.restore();
                return Err(format!("Não foi possível validar os dados descompactados de {}: {error}", safe_id));
            }
        };
        if !canonical_data.starts_with(&canonical_car) {
            let _ = restore.restore();
            return Err(format!("A pasta data de {} aponta para fora do carro.", safe_id));
        }
        if fs::symlink_metadata(&backup).is_ok() {
            let _ = restore.restore();
            return Err(format!("Já existe um backup de data.acd para {}. Restaure-o antes de iniciar outra sessão.", safe_id));
        }
        if let Err(error) = fs::rename(&archive, &backup) {
            let _ = restore.restore();
            return Err(format!("Não foi possível ativar os dados descompactados de {}: {error}", safe_id));
        }
        restore.backups.push((archive, backup));
    }

    if config.extended_physics {
        if let Err(error) = prepare_extended_physics(root, std::slice::from_ref(&config.car_id), &mut restore) {
            let restore_error = restore.restore().err();
            return Err(restore_error.map(|detail| format!("{error}. {detail}")).unwrap_or(error));
        }
    }

    if restore.backups.is_empty() { Ok(None) } else { Ok(Some(restore)) }
}

fn csp_is_active(root: &std::path::Path) -> bool {
    if !root.join("dwrite.dll").is_file() { return false; }
    let config = root.join("extension").join("config").join("general.ini");
    let Ok(content) = std::fs::read_to_string(config) else { return false; };
    let mut in_basic = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_basic = line[1..line.len() - 1].eq_ignore_ascii_case("BASIC");
        } else if in_basic {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("ENABLED") {
                    return value.trim() == "1";
                }
            }
        }
    }
    false
}

fn extended_version(content: &str) -> Result<Option<String>, String> {
    let mut in_header = false;
    let mut found = false;
    let mut output = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_header = trimmed[1..trimmed.len() - 1].eq_ignore_ascii_case("HEADER");
        }
        if in_header {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("VERSION") {
                    found = true;
                    let version = value.trim();
                    if version.to_ascii_lowercase().starts_with("extended-") {
                        return Ok(None);
                    }
                    if version.is_empty() {
                        return Err("A versão em [HEADER] VERSION está vazia.".into());
                    }
                    output.push(format!("{}extended-{}", &line[..line.find('=').unwrap() + 1], version));
                    continue;
                }
            }
        }
        output.push(line.to_owned());
    }
    if !found { return Err("O arquivo data/car.ini não possui [HEADER] VERSION.".into()); }
    let mut result = output.join("\n");
    if content.ends_with('\n') { result.push('\n'); }
    Ok(Some(result))
}

fn prepare_extended_physics(
    root: &std::path::Path,
    car_ids: &[String],
    restore: &mut CarDataRestore,
) -> Result<(), String> {
    use std::fs;
    for car_id in car_ids {
        let safe_id = id_value(car_id, "");
        let car_directory = root.join("content").join("cars").join(&safe_id);
        let data_directory = car_directory.join("data");
        let car_ini = data_directory.join("car.ini");
        let backup = data_directory.join("car.ini.gc-backup");
        let data_metadata = fs::symlink_metadata(&data_directory)
            .map_err(|error| format!("Não foi possível verificar os dados de {}: {error}", safe_id))?;
        if data_metadata.file_type().is_symlink() || !data_metadata.is_dir() {
            return Err(format!("A pasta data de {} é inválida.", safe_id));
        }
        let canonical_data = data_directory.canonicalize()
            .map_err(|error| format!("Não foi possível abrir os dados de {}: {error}", safe_id))?;
        let canonical_car = car_directory.canonicalize()
            .map_err(|error| format!("Não foi possível validar o carro {}: {error}", safe_id))?;
        if !canonical_data.starts_with(&canonical_car) {
            return Err(format!("A pasta data de {} aponta para fora do carro.", safe_id));
        }
        let metadata = fs::symlink_metadata(&car_ini)
            .map_err(|error| format!("Arquivo data/car.ini ausente para {}: {error}", safe_id))?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(format!("Arquivo data/car.ini inválido para {}.", safe_id));
        }
        if fs::symlink_metadata(&backup).is_ok() {
            return Err(format!("Já existe um backup de extended physics para {}. Restaure-o antes de iniciar.", safe_id));
        }
        let content = fs::read_to_string(&car_ini)
            .map_err(|error| format!("Não foi possível ler data/car.ini de {}: {error}", safe_id))?;
        let Some(updated) = extended_version(&content)? else { continue; };
        fs::copy(&car_ini, &backup)
            .map_err(|error| format!("Não foi possível preservar data/car.ini de {}: {error}", safe_id))?;
        restore.backups.push((car_ini.clone(), backup));
        let temporary = data_directory.join("car.ini.gc-tmp");
        if let Err(error) = fs::write(&temporary, updated.as_bytes()) {
            let _ = fs::remove_file(&temporary);
            return Err(format!("Não foi possível preparar extended physics para {}: {error}", safe_id));
        }
        if let Err(error) = fs::remove_file(&car_ini) {
            let _ = fs::remove_file(&temporary);
            return Err(format!("Não foi possível preparar data/car.ini de {} para atualização: {error}", safe_id));
        }
        if let Err(error) = fs::rename(&temporary, &car_ini) {
            let _ = fs::remove_file(&temporary);
            return Err(format!("Não foi possível ativar extended physics para {}: {error}", safe_id));
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct ConfigFileRestore {
    target: std::path::PathBuf,
    backup: std::path::PathBuf,
    generated_marker: std::path::PathBuf,
}

impl ConfigFileRestore {
    fn restore(self) -> Result<(), String> {
        use std::fs;
        if self.backup.is_file() {
            if self.target.exists() {
                fs::remove_file(&self.target).map_err(|error| format!("Não foi possível substituir {}: {error}", self.target.display()))?;
            }
            fs::rename(&self.backup, &self.target)
                .map_err(|error| format!("Não foi possível restaurar {}: {error}", self.target.display()))?;
        } else if self.generated_marker.is_file() && self.target.exists() {
            fs::remove_file(&self.target)
                .map_err(|error| format!("Não foi possível remover {}: {error}", self.target.display()))?;
        }
        let _ = fs::remove_file(self.generated_marker);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct RaceIniRestore {
    race: ConfigFileRestore,
    assists: ConfigFileRestore,
    controls: Option<ConfigFileRestore>,
}

impl RaceIniRestore {
    pub fn restore(self) -> Result<(), String> {
        let race_result = self.race.restore();
        let assists_result = self.assists.restore();
        let controls_result = self.controls.map(ConfigFileRestore::restore).unwrap_or(Ok(()));
        let mut errors = Vec::new();
        if let Err(error) = race_result { errors.push(error); }
        if let Err(error) = assists_result { errors.push(error); }
        if let Err(error) = controls_result { errors.push(error); }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
    }
}

fn write_config_file(directory: &std::path::Path, filename: &str, content: &str) -> Result<ConfigFileRestore, String> {
    use std::fs;
    let target = directory.join(filename);
    let backup = directory.join(format!("{filename}.gc-backup"));
    let generated_marker = directory.join(format!("{filename}.gc-generated"));
    let temporary = directory.join(format!("{filename}.gc-tmp"));

    if backup.exists() {
        return Err(format!(
            "Já existe um backup pendente para {}. Restaure as configurações anteriores antes de iniciar outra sessão.",
            target.display()
        ));
    }

    if target.is_file() && !backup.exists() {
        fs::copy(&target, &backup)
            .map_err(|error| format!("Não foi possível preservar {}: {error}", target.display()))?;
        let _ = fs::remove_file(&generated_marker);
    } else if !target.exists() && !backup.exists() && !generated_marker.exists() {
        fs::write(&generated_marker, b"GC Launcher generated this configuration")
            .map_err(|error| format!("Não foi possível registrar {}: {error}", target.display()))?;
    }

    fs::write(&temporary, content.as_bytes())
        .map_err(|error| format!("Não foi possível gravar {} temporariamente: {error}", target.display()))?;
    if target.exists() {
        fs::remove_file(&target).map_err(|error| {
            let _ = fs::remove_file(&temporary);
            format!("Não foi possível substituir {}: {error}", target.display())
        })?;
    }
    if let Err(error) = fs::rename(&temporary, &target) {
        let _ = fs::remove_file(&temporary);
        if backup.is_file() {
            let _ = fs::copy(&backup, &target);
        }
        return Err(format!("Não foi possível finalizar {}: {error}", target.display()));
    }

    Ok(ConfigFileRestore { target, backup, generated_marker })
}

pub fn write_race_ini_for_profile(profile: &std::path::Path, config: &SessionConfig) -> Result<(std::path::PathBuf, RaceIniRestore), String> {
    use std::fs;
    let race_content = render_race_ini(config)?;
    let assists_content = render_assists_ini(config);
    let directory = profile.join("Documents").join("Assetto Corsa").join("cfg");
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Não foi possível criar a pasta de configurações do Assetto Corsa: {error}"))?;

    let race_restore = write_config_file(&directory, "race.ini", &race_content)?;
    let race_path = race_restore.target.clone();
    let assists_restore = match write_config_file(&directory, "assists.ini", &assists_content) {
        Ok(restore) => restore,
        Err(error) => {
            let _ = race_restore.restore();
            return Err(error);
        }
    };
    let controls_restore = if config.controls_preset.trim().is_empty() {
        None
    } else {
        let controllers = directory.join("controllers");
        let source = controllers.join(&config.controls_preset);
        if !source.extension().and_then(|extension| extension.to_str())
            .map(|extension| extension.eq_ignore_ascii_case("ini")).unwrap_or(false) {
            let _ = assists_restore.restore();
            let _ = race_restore.restore();
            return Err("O preset de controles precisa ser um arquivo .ini.".into());
        }
        let source_metadata = fs::symlink_metadata(&source)
            .map_err(|error| format!("Preset de controles não encontrado: {error}"));
        let source_metadata = match source_metadata {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => metadata,
            Ok(_) => {
                let _ = assists_restore.restore();
                let _ = race_restore.restore();
                return Err("O preset de controles não é um arquivo INI válido.".into());
            }
            Err(error) => {
                let _ = assists_restore.restore();
                let _ = race_restore.restore();
                return Err(error);
            }
        };
        let _ = source_metadata;
        let relative = std::path::Path::new(&config.controls_preset);
        if relative.is_absolute() || relative.components().any(|component| !matches!(component, std::path::Component::Normal(_))) {
            let _ = assists_restore.restore();
            let _ = race_restore.restore();
            return Err("O caminho do preset de controles é inválido.".into());
        }
        let canonical_controllers = controllers.canonicalize()
            .map_err(|error| format!("Pasta de presets de controles indisponível: {error}"));
        let canonical_source = source.canonicalize()
            .map_err(|error| format!("Preset de controles indisponível: {error}"));
        let (canonical_controllers, canonical_source) = match (canonical_controllers, canonical_source) {
            (Ok(base), Ok(file)) if file.starts_with(&base) => (base, file),
            _ => {
                let _ = assists_restore.restore();
                let _ = race_restore.restore();
                return Err("O preset de controles aponta para fora da pasta permitida.".into());
            }
        };
        let _ = (canonical_controllers, canonical_source);
        let controls_content = match fs::read_to_string(&source) {
            Ok(content) => content,
            Err(error) => {
                let _ = assists_restore.restore();
                let _ = race_restore.restore();
                return Err(format!("Não foi possível ler o preset de controles: {error}"));
            }
        };
        match write_config_file(&directory, "controls.ini", &controls_content) {
            Ok(restore) => Some(restore),
            Err(error) => {
                let _ = assists_restore.restore();
                let _ = race_restore.restore();
                return Err(error);
            }
        }
    };

    Ok((race_path, RaceIniRestore { race: race_restore, assists: assists_restore, controls: controls_restore }))
}

pub fn race_ini_restore_available(profile: &std::path::Path) -> bool {
    let directory = profile.join("Documents").join("Assetto Corsa").join("cfg");
    ["race.ini", "assists.ini", "controls.ini"].iter().any(|name| {
        directory.join(format!("{name}.gc-backup")).is_file()
            || directory.join(format!("{name}.gc-generated")).is_file()
    })
}

pub fn restore_race_ini_for_profile(profile: &std::path::Path) -> Result<(), String> {
    let directory = profile.join("Documents").join("Assetto Corsa").join("cfg");
    RaceIniRestore {
        race: ConfigFileRestore {
            target: directory.join("race.ini"),
            backup: directory.join("race.ini.gc-backup"),
            generated_marker: directory.join("race.ini.gc-generated"),
        },
        assists: ConfigFileRestore {
            target: directory.join("assists.ini"),
            backup: directory.join("assists.ini.gc-backup"),
            generated_marker: directory.join("assists.ini.gc-generated"),
        },
        controls: Some(ConfigFileRestore {
            target: directory.join("controls.ini"),
            backup: directory.join("controls.ini.gc-backup"),
            generated_marker: directory.join("controls.ini.gc-generated"),
        }),
    }.restore()
}

pub fn restore_previous_race_ini() -> Result<(), String> {
    let profile = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "O perfil do usuário do Wine/Windows não foi localizado.".to_owned())?;
    restore_race_ini_for_profile(&profile)
}

pub fn previous_race_ini_available() -> bool {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .map(|profile| race_ini_restore_available(&profile))
        .unwrap_or(false)
}

pub fn write_race_ini(config: &SessionConfig) -> Result<(std::path::PathBuf, RaceIniRestore), String> {
    let profile = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "O perfil do usuário do Wine/Windows não foi localizado.".to_owned())?;
    write_race_ini_for_profile(&profile, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_config() -> SessionConfig {
        SessionConfig {
            session: 2, car_id: "ks_ferrari_sf15t".into(), skin_id: "default".into(),
            player_driver_name: "Test Driver".into(), player_nationality: "BRA".into(),
            player_setup: "High Downforce".into(),
            track_id: "ks_barcelona".into(), track_layout: "layout_gp".into(),
            laps: 5, duration_minutes: 20.0, weekend_practice_minutes: 10.0,
            weekend_qualifying_minutes: 15.0, ai_level: 90.0, penalties: true,
            jump_start_penalty: "Drive-through".into(), starting_position: 3,
            random_starting_position: false, start_from: "Starting grid".into(),
            player_ballast: 10.0, player_restrictor: 0.0, time_hours: 14.0,
            time_multiplier: 1.0,
            ambient_temperature: 22.0, road_temperature: 31.4, custom_road_temperature: false,
            wind_speed_min: 4.0, wind_speed_max: 4.0, wind_direction: 180.0,
            weather: "Clear".into(), track_state: "Optimum".into(),
            track_session_start: 100.0, track_session_transfer: 100.0,
            track_randomness: 0.0, track_lap_gain: 1.0,
            ghost_car: false, record_ghost: false, ghost_advantage: 0.5,
            abs: 1, traction_control: 0, auto_clutch: true,
            fuel: true, tyre_wear: true, damage: true, damage_multiplier: 100.0, tyre_blankets: false,
            use_unpacked_data: false,
            controls_preset: String::new(),
            extended_physics: false,
            ideal_line: false, auto_blip: false, stability_control: 0.0,
            auto_brake: false, auto_shifter: false, slipstream: true,
            opponents: vec![Opponent {
                car_id: "ks_mercedes_amg_gt3".into(), skin_id: "black".into(), setup: "GT3 Sprint".into(),
                driver_name: "Driver 1".into(), nationality: "DEU".into(),
                ai_level: 95.0, aggression: 60.0, ballast: 5.0, restrictor: 0.0,
            }],
        }
    }

    #[test]
    fn safe_content_ids_reject_path_components_and_separators() {
        assert_eq!(safe_content_id("ks_ferrari_sf15t"), "ks_ferrari_sf15t");
        assert!(safe_content_id("../outside").is_empty());
        assert!(safe_content_id("..").is_empty());
        assert!(safe_content_id(".").is_empty());
        assert!(safe_content_id("folder/car").is_empty());
    }

    #[test]
    fn race_ini_contains_player_grid_and_race_rules() {
        let ini = render_race_ini(&base_config()).unwrap();
        assert!(ini.contains("CARS=2"));
        assert!(ini.contains("PRESET=5"));
        assert!(ini.contains("SESSION_START=100.00"));
        assert!(ini.contains("SESSION_TRANSFER=100.00"));
        assert!(ini.contains("RANDOMNESS=0.00"));
        assert!(ini.contains("LAP_GAIN=1.00"));
        assert!(ini.contains("DRIVER_NAME=Test Driver"));
        assert!(ini.contains("NATIONALITY=BRA"));
        assert!(ini.contains("SETUP=High Downforce"));
        assert!(ini.contains("RACE_LAPS=5"));
        assert!(ini.contains("JUMP_START_PENALTY=2"));
        assert!(ini.contains("[CAR_1]"));
        assert!(ini.contains("MODEL=ks_mercedes_amg_gt3"));
        assert!(ini.contains("SETUP=GT3 Sprint"));
        assert!(ini.contains("STARTING_POSITION=2"));
        assert!(ini.contains("SUN_ANGLE=16.00"));
        assert!(ini.contains("TIME_MULT=1.00"));
        let assists = render_assists_ini(&base_config());
        assert!(assists.contains("ABS=1"));
        assert!(assists.contains("TRACTION_CONTROL=0"));
        assert!(assists.contains("AUTO_CLUTCH=1"));
        assert!(assists.contains("IDEAL_LINE=0"));
        assert!(assists.contains("AUTO_BLIP=0"));
        assert!(assists.contains("STABILITY_CONTROL=0"));
        assert!(assists.contains("AUTO_BRAKE=0"));
        assert!(assists.contains("AUTO_SHIFTER=0"));
        assert!(assists.contains("SLIPSTREAM=1"));
        assert!(assists.contains("FUEL_RATE=1"));
        assert!(assists.contains("TYRE_WEAR=1"));
        assert!(assists.contains("DAMAGE=100.00"));
    }

    #[test]
    fn assists_ini_preserves_all_abs_and_tc_modes() {
        let mut config = base_config();
        config.abs = 2;
        config.traction_control = 1;
        let ini = render_assists_ini(&config);
        assert!(ini.contains("ABS=2"));
        assert!(ini.contains("TRACTION_CONTROL=1"));
        config.abs = 9;
        config.traction_control = 9;
        let ini = render_assists_ini(&config);
        assert!(ini.contains("ABS=2"));
        assert!(ini.contains("TRACTION_CONTROL=2"));
    }

    #[test]
    fn damage_multiplier_is_serialized_when_damage_is_enabled() {
        let mut config = base_config();
        config.damage_multiplier = 275.5;
        assert!(render_assists_ini(&config).contains("DAMAGE=275.50"));
    }

    #[test]
    fn disabling_damage_sets_zero_damage_multiplier() {
        let mut config = base_config();
        config.damage = false;
        let ini = render_assists_ini(&config);
        assert!(ini.contains("VISUALDAMAGE=0"));
        assert!(ini.contains("DAMAGE=0"));
    }

    #[test]
    fn assists_ini_writes_all_quick_drive_assist_options() {
        let mut config = base_config();
        config.ideal_line = true;
        config.auto_blip = true;
        config.stability_control = 55.5;
        config.auto_brake = true;
        config.auto_shifter = true;
        config.slipstream = false;
        let ini = render_assists_ini(&config);
        assert!(ini.contains("IDEAL_LINE=1"));
        assert!(ini.contains("AUTO_BLIP=1"));
        assert!(ini.contains("STABILITY_CONTROL=56"));
        assert!(ini.contains("AUTO_BRAKE=1"));
        assert!(ini.contains("AUTO_SHIFTER=1"));
        assert!(ini.contains("SLIPSTREAM=0"));
    }

    #[test]
    fn custom_road_temperature_overrides_derived_temperature() {
        let mut config = base_config();
        config.custom_road_temperature = true;
        config.road_temperature = 42.6;
        assert!(render_race_ini(&config).unwrap().contains("ROAD=43"));
        config.road_temperature = 90.0;
        assert!(render_race_ini(&config).unwrap().contains("ROAD=60"));
    }

    #[test]
    fn wind_speed_range_is_clamped_and_serialized() {
        let mut config = base_config();
        config.wind_speed_min = 5.5;
        config.wind_speed_max = 18.0;
        let ini = render_race_ini(&config).unwrap();
        assert!(ini.contains("SPEED_KMH_MIN=5.50"));
        assert!(ini.contains("SPEED_KMH_MAX=18.00"));
        config.wind_speed_max = 45.0;
        assert!(render_race_ini(&config).unwrap().contains("SPEED_KMH_MAX=35.00"));
    }

    #[test]
    fn lighting_time_multiplier_is_clamped_and_serialized() {
        let mut config = base_config();
        config.time_multiplier = 12.5;
        assert!(render_race_ini(&config).unwrap().contains("TIME_MULT=12.50"));
        config.time_multiplier = 100.0;
        assert!(render_race_ini(&config).unwrap().contains("TIME_MULT=60.00"));
    }

    #[test]
    fn custom_track_grip_values_override_the_selected_preset() {
        let mut config = base_config();
        config.track_state = "Dusty".into();
        config.track_session_start = 91.5;
        config.track_session_transfer = 72.0;
        config.track_randomness = 4.0;
        config.track_lap_gain = 250.0;
        let ini = render_race_ini(&config).unwrap();
        assert!(ini.contains("PRESET=0"));
        assert!(ini.contains("SESSION_START=91.50"));
        assert!(ini.contains("SESSION_TRANSFER=72.00"));
        assert!(ini.contains("RANDOMNESS=4.00"));
        assert!(ini.contains("LAP_GAIN=250.00"));
    }

    #[test]
    fn named_track_state_presets_match_assetto_corsa_values() {
        assert_eq!(track_properties("Dusty"), (0, 86, 50, 1, 30));
        assert_eq!(track_properties("Old"), (1, 89, 80, 3, 50));
        assert_eq!(track_properties("Slow"), (2, 96, 80, 1, 300));
        assert_eq!(track_properties("Green"), (3, 95, 90, 2, 132));
        assert_eq!(track_properties("Fast"), (4, 98, 80, 2, 700));
        assert_eq!(track_properties("Optimum"), (5, 100, 100, 0, 1));
    }

    #[test]
    fn weather_mapping_preserves_installed_custom_weather_ids() {
        assert_eq!(weather_id("Clear"), "3_clear");
        assert_eq!(weather_id("6_light_rain"), "6_light_rain");
        assert_eq!(weather_id("sol_custom_weather"), "sol_custom_weather");
        assert_eq!(weather_id(""), "3_clear");
    }

    #[test]
    fn practice_and_qualifying_include_configured_opponents() {
        for session in [0, 1] {
            let mut config = base_config();
            config.session = session;
            let ini = render_race_ini(&config).unwrap();
            assert!(ini.contains("CARS=2"));
            assert!(ini.contains("[CAR_1]"));
            assert!(ini.contains("MODEL=ks_mercedes_amg_gt3"));
        }
    }

    #[test]
    fn weekend_ini_has_practice_qualifying_and_race_sessions() {
        let mut config = base_config();
        config.session = 8;
        let ini = render_race_ini(&config).unwrap();
        assert!(ini.contains("[SESSION_0]\nNAME=Practice\nTYPE=1"));
        assert!(ini.contains("[SESSION_1]\nNAME=Qualifying\nTYPE=2"));
        assert!(ini.contains("[SESSION_2]\nNAME=Race\nTYPE=3"));
    }

    #[test]
    fn identifiers_and_driver_text_cannot_inject_ini_sections() {
        let mut config = base_config();
        config.car_id = "car\n[EVIL]".into();
        config.opponents[0].driver_name = "driver\n[EVIL]=1".into();
        let ini = render_race_ini(&config).unwrap();
        assert!(!ini.contains("[EVIL]"));
        assert!(ini.contains("MODEL=car"));
    }

    
    #[test]
    fn race_ini_writer_preserves_and_restores_existing_user_config() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let profile = std::env::temp_dir().join(format!("gc-race-ini-{nonce}"));
        let cfg = profile.join("Documents").join("Assetto Corsa").join("cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join("race.ini"), "ORIGINAL_CONFIG=1").unwrap();
        fs::write(cfg.join("assists.ini"), "ORIGINAL_ASSISTS=1").unwrap();

        let (path, restore) = write_race_ini_for_profile(&profile, &base_config()).unwrap();
        let generated = fs::read_to_string(&path).unwrap();
        assert!(generated.contains("TRACK=ks_barcelona"));
        assert!(cfg.join("race.ini.gc-backup").is_file());
        assert!(cfg.join("assists.ini.gc-backup").is_file());

        restore.restore().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "ORIGINAL_CONFIG=1");
        assert_eq!(fs::read_to_string(cfg.join("assists.ini")).unwrap(), "ORIGINAL_ASSISTS=1");
        let _ = fs::remove_dir_all(profile);
    }

    #[test]
    fn pending_backup_prevents_overwriting_the_original_configuration() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let profile = std::env::temp_dir().join(format!("gc-race-pending-{nonce}"));
        let cfg = profile.join("Documents").join("Assetto Corsa").join("cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join("race.ini"), "CURRENT_CONFIG=1").unwrap();
        fs::write(cfg.join("race.ini.gc-backup"), "ORIGINAL_CONFIG=1").unwrap();

        let result = write_race_ini_for_profile(&profile, &base_config());
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(cfg.join("race.ini")).unwrap(), "CURRENT_CONFIG=1");
        assert_eq!(fs::read_to_string(cfg.join("race.ini.gc-backup")).unwrap(), "ORIGINAL_CONFIG=1");
        let _ = fs::remove_dir_all(profile);
    }

    #[test]
    fn unpacked_data_is_enabled_for_player_and_opponent_and_restored() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("gc-unpacked-{nonce}"));
        let player = root.join("content/cars/ks_ferrari_sf15t");
        let opponent = root.join("content/cars/ks_mercedes_amg_gt3");
        fs::create_dir_all(player.join("data")).unwrap();
        fs::create_dir_all(opponent.join("data")).unwrap();
        fs::write(player.join("data.acd"), b"player archive").unwrap();
        fs::write(opponent.join("data.acd"), b"opponent archive").unwrap();

        let mut config = base_config();
        config.use_unpacked_data = true;
        let restore = prepare_unpacked_data(&root, &config).unwrap().unwrap();
        assert!(!player.join("data.acd").exists());
        assert!(!opponent.join("data.acd").exists());
        assert!(player.join("data.acd.gc-backup").is_file());
        assert!(opponent.join("data.acd.gc-backup").is_file());

        restore.restore().unwrap();
        assert_eq!(fs::read(player.join("data.acd")).unwrap(), b"player archive");
        assert_eq!(fs::read(opponent.join("data.acd")).unwrap(), b"opponent archive");
        assert!(!player.join("data.acd.gc-backup").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn extended_physics_updates_unpacked_car_ini_and_restores_it() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("gc-extended-physics-{nonce}"));
        let player = root.join("content/cars/ks_ferrari_sf15t");
        let opponent = root.join("content/cars/ks_mercedes_amg_gt3");
        fs::create_dir_all(player.join("data")).unwrap();
        fs::create_dir_all(&opponent).unwrap();
        fs::create_dir_all(root.join("extension/config")).unwrap();
        fs::write(root.join("dwrite.dll"), b"csp").unwrap();
        fs::write(root.join("extension/config/general.ini"), "[BASIC]\nENABLED=1\n").unwrap();
        fs::write(player.join("data/car.ini"), "[HEADER]\nVERSION=1\n").unwrap();

        let mut config = base_config();
        config.extended_physics = true;
        let restore = prepare_unpacked_data(&root, &config).unwrap().unwrap();
        assert!(fs::read_to_string(player.join("data/car.ini")).unwrap().contains("VERSION=extended-1"));
        restore.restore().unwrap();
        assert_eq!(fs::read_to_string(player.join("data/car.ini")).unwrap(), "[HEADER]\nVERSION=1\n");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn extended_physics_requires_active_csp() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("gc-extended-no-csp-{nonce}"));
        fs::create_dir_all(root.join("content/cars")).unwrap();
        let mut config = base_config();
        config.extended_physics = true;
        assert!(prepare_unpacked_data(&root, &config).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn interrupted_unpacked_data_can_be_restored_from_installation_root() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("gc-unpacked-recovery-{nonce}"));
        let car = root.join("content/cars/ks_ferrari_sf15t");
        fs::create_dir_all(car.join("data")).unwrap();
        fs::write(car.join("data.acd.gc-backup"), b"original archive").unwrap();
        fs::write(car.join("data/car.ini"), "[HEADER]\\nVERSION=extended-1\\n").unwrap();
        fs::write(car.join("data/car.ini.gc-backup"), "[HEADER]\\nVERSION=1\\n").unwrap();
        assert!(unpacked_data_restore_available(&root));
        assert_eq!(restore_unpacked_data_for_root(&root).unwrap(), 1);
        assert_eq!(fs::read(car.join("data.acd")).unwrap(), b"original archive");
        assert_eq!(fs::read_to_string(car.join("data/car.ini")).unwrap(), "[HEADER]\\nVERSION=1\\n");
        assert!(!unpacked_data_restore_available(&root));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unpacked_data_refuses_to_overwrite_an_existing_backup() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("gc-unpacked-pending-{nonce}"));
        let player = root.join("content/cars/ks_ferrari_sf15t");
        fs::create_dir_all(player.join("data")).unwrap();
        fs::write(player.join("data.acd"), b"current archive").unwrap();
        fs::write(player.join("data.acd.gc-backup"), b"pending backup").unwrap();

        let mut config = base_config();
        config.use_unpacked_data = true;
        assert!(prepare_unpacked_data(&root, &config).is_err());
        assert_eq!(fs::read(player.join("data.acd")).unwrap(), b"current archive");
        assert_eq!(fs::read(player.join("data.acd.gc-backup")).unwrap(), b"pending backup");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn selected_controls_preset_is_applied_and_restored() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let profile = std::env::temp_dir().join(format!("gc-controls-preset-{nonce}"));
        let cfg = profile.join("Documents/Assetto Corsa/cfg");
        let presets = cfg.join("controllers/savedsetups");
        fs::create_dir_all(&presets).unwrap();
        fs::write(cfg.join("controls.ini"), b"ORIGINAL_CONTROLS=1").unwrap();
        fs::write(presets.join("GT3.ini"), "[HEADER]\nINPUT_METHOD=2\n").unwrap();

        let mut config = base_config();
        config.controls_preset = "savedsetups/GT3.ini".into();
        let (_, restore) = write_race_ini_for_profile(&profile, &config).unwrap();
        assert!(fs::read_to_string(cfg.join("controls.ini")).unwrap().contains("INPUT_METHOD=2"));
        restore.restore().unwrap();
        assert_eq!(fs::read_to_string(cfg.join("controls.ini")).unwrap(), "ORIGINAL_CONTROLS=1");
        let _ = fs::remove_dir_all(profile);
    }

    #[test]
    fn controls_preset_path_traversal_is_rejected_without_losing_config() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let profile = std::env::temp_dir().join(format!("gc-controls-invalid-{nonce}"));
        let cfg = profile.join("Documents/Assetto Corsa/cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join("race.ini"), "ORIGINAL_RACE=1").unwrap();
        let mut config = base_config();
        config.controls_preset = "../../outside.ini".into();
        assert!(write_race_ini_for_profile(&profile, &config).is_err());
        assert_eq!(fs::read_to_string(cfg.join("race.ini")).unwrap(), "ORIGINAL_RACE=1");
        let _ = fs::remove_dir_all(profile);
    }

    #[test]
    fn race_ini_writer_removes_file_when_no_previous_config_existed() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let profile = std::env::temp_dir().join(format!("gc-race-new-{nonce}"));
        let (path, restore) = write_race_ini_for_profile(&profile, &base_config()).unwrap();
        assert!(path.is_file());
        assert!(path.parent().unwrap().join("assists.ini").is_file());
        restore.restore().unwrap();
        assert!(!path.exists());
        assert!(!path.parent().unwrap().join("assists.ini").exists());
        let _ = fs::remove_dir_all(profile);
    }


    #[test]
    fn track_day_uses_configured_duration_and_opponent_grid() {
        let mut config = base_config();
        config.session = 4;
        config.duration_minutes = 45.0;
        let ini = render_race_ini(&config).unwrap();
        assert!(ini.contains("CARS=2"));
        assert!(ini.contains("NAME=Track Day"));
        assert!(ini.contains("DURATION_MINUTES=45.00"));
        assert!(ini.contains("SPAWN_SET=PIT"));
        assert!(ini.contains("__SPEED_LIMIT=0"));
    }

    #[test]
    fn drag_session_creates_a_second_car_and_drag_match_settings() {
        let mut config = base_config();
        config.session = 6;
        config.opponents.clear();
        let ini = render_race_ini(&config).unwrap();
        assert!(ini.contains("CARS=2"));
        assert!(ini.contains("[CAR_1]"));
        assert!(ini.contains("DRIVER_NAME=Bot"));
        assert!(ini.contains("[SESSION_0]\nNAME=Drag Race\nTYPE=7"));
        assert!(ini.contains("MATCHES=10"));
    }

    #[test]
    fn invalid_selection_and_oversized_grid_are_rejected() {
        let mut config = base_config();
        config.car_id.clear();
        assert!(render_race_ini(&config).is_err());
        let mut config = base_config();
        config.opponents = vec![config.opponents[0].clone(); 30];
        assert!(render_race_ini(&config).is_err());
    }
}
