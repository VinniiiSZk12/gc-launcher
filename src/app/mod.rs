use eframe::egui::{self, Align, Color32, FontId, Layout, RichText, Stroke, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use crate::core::ac_root::{self, AcInstallation};
use crate::core::quick_drive::{self, CarDataRestore, Opponent as RaceOpponent, RaceIniRestore, SessionConfig};

const BG: Color32 = Color32::from_rgb(24, 26, 30);
const PANEL: Color32 = Color32::from_rgb(31, 34, 39);
const PANEL_ALT: Color32 = Color32::from_rgb(38, 42, 48);
const BORDER: Color32 = Color32::from_rgb(55, 60, 68);
const TEXT: Color32 = Color32::from_rgb(226, 229, 234);
const MUTED: Color32 = Color32::from_rgb(145, 152, 163);
const ACCENT: Color32 = Color32::from_rgb(64, 151, 220);
const GREEN: Color32 = Color32::from_rgb(91, 183, 127);
const MAX_PREVIEW_TEXTURES: usize = 48;
const MAX_PREVIEW_TRACKED_PATHS: usize = 96;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Home, Drive, Cars, Tracks, Content, Weather, Showrooms, Apps, Downloads, Settings, About }
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsPage { General, Assetto, Controls, Video, Audio, Csp, Content, Developer }
fn default_race_laps() -> u32 { 5 }
fn default_session_duration() -> f32 { 20.0 }
fn default_weekend_practice_duration() -> f32 { 10.0 }
fn default_weekend_qualifying_duration() -> f32 { 15.0 }
fn default_ai_level() -> f32 { 90.0 }
fn default_ai_level_min() -> f32 { 85.0 }
fn default_aggression_min() -> f32 { 0.0 }
fn default_jump_start_penalty() -> String { "Disabled".into() }
fn default_ghost_advantage() -> f32 { 0.5 }
fn default_slipstream() -> bool { true }
fn default_time_multiplier() -> f32 { 1.0 }
fn default_track_session_start() -> Option<f32> { None }
fn default_track_session_transfer() -> Option<f32> { None }
fn default_track_randomness() -> Option<f32> { None }
fn default_track_lap_gain() -> Option<f32> { None }
fn default_wind_speed_min() -> Option<f32> { None }
fn default_wind_speed_max() -> Option<f32> { None }
fn default_road_temperature() -> Option<f32> { None }
fn default_abs_mode() -> Option<u8> { None }
fn default_traction_control_mode() -> Option<u8> { None }
fn default_damage_multiplier() -> Option<f32> { None }
fn default_random_skin() -> bool { true }
fn default_driver_name() -> String { "GC Driver".into() }
fn controls_preset_label(value: &str) -> String {
    std::path::Path::new(value).file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| value.to_owned())
}

fn scan_controls_presets() -> Vec<String> {
    fn visit(directory: &std::path::Path, base: &std::path::Path, depth: usize, output: &mut Vec<String>) {
        if depth > 8 { return; }
        let Ok(entries) = std::fs::read_dir(directory) else { return; };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue; };
            if kind.is_symlink() { continue; }
            if kind.is_dir() {
                visit(&path, base, depth + 1, output);
            } else if kind.is_file()
                && path.extension().and_then(|extension| extension.to_str())
                    .map(|extension| extension.eq_ignore_ascii_case("ini")).unwrap_or(false) {
                if let Ok(relative) = path.strip_prefix(base) {
                    let value = relative.components()
                        .filter_map(|component| match component {
                            std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                            _ => None,
                        }).collect::<Vec<_>>().join("/");
                    if !value.is_empty() { output.push(value); }
                }
            }
        }
    }
    let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) else {
        return Vec::new();
    };
    let base = profile.join("Documents").join("Assetto Corsa").join("cfg").join("controllers");
    let mut options = Vec::new();
    visit(&base, &base, 0, &mut options);
    options.sort_by_key(|value| value.to_ascii_lowercase());
    options
}

fn scan_showrooms(root: &std::path::Path) -> Vec<(String, PathBuf, Option<PathBuf>)> {
    let directory = root.join("content").join("showroom");
    let mut entries = std::fs::read_dir(directory).ok().into_iter().flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let preview = ["preview.png", "preview.jpg", "preview.jpeg", "preview.webp", "image.png", "image.jpg"]
                .iter().map(|file| path.join(file)).find(|candidate| candidate.is_file());
            (name, path, preview)
        }).collect::<Vec<_>>();
    entries.sort_by_key(|(name, path, _)| (name.to_ascii_lowercase(), path.to_string_lossy().to_ascii_lowercase()));
    entries
}

fn scan_applications(root: &std::path::Path) -> Vec<(String, String, PathBuf, usize, Option<PathBuf>)> {
    let mut entries = Vec::new();
    for (kind, directory) in [
        ("Python", root.join("apps").join("python")),
        ("Lua", root.join("apps").join("lua")),
        ("Lua", root.join("extension").join("lua").join("apps")),
        ("Ferramenta", root.join("apps")),
    ] {
        for entry in std::fs::read_dir(directory).ok().into_iter().flatten().filter_map(Result::ok) {
            if !entry.file_type().map(|file_type| file_type.is_dir()).unwrap_or(false) { continue; }
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind == "Ferramenta" && matches!(name.to_ascii_lowercase().as_str(), "python" | "lua") { continue; }
            let path = entry.path();
            let file_count = std::fs::read_dir(&path).ok().into_iter().flatten()
                .filter_map(Result::ok)
                .filter(|item| item.file_type().map(|kind| kind.is_file()).unwrap_or(false))
                .count();
            let preview = ["preview.png", "preview.jpg", "preview.jpeg", "preview.webp", "icon.png", "icon.jpg", "logo.png", "logo.jpg", "thumbnail.png"]
                .iter().map(|file| path.join(file)).find(|candidate| candidate.is_file());
            entries.push((kind.to_owned(), name, path, file_count, preview));
        }
    }
    entries.sort_by_key(|(_, name, path, _, _)| (name.to_ascii_lowercase(), path.to_string_lossy().to_ascii_lowercase()));
    entries
}

type ContentScanResult = (
    u64,
    Vec<crate::core::content::ContentEntry>,
    Vec<crate::core::content::ContentEntry>,
    Vec<String>,
    HashMap<String, Option<PathBuf>>,
    Vec<String>,
    Vec<(String, PathBuf, Option<PathBuf>)>,
    Vec<(String, String, PathBuf, usize, Option<PathBuf>)>,
);

fn scan_weather_previews(root: &std::path::Path) -> HashMap<String, Option<PathBuf>> {
    let mut previews = HashMap::new();
    for directory in [
        root.join("content").join("weather"),
        root.join("extension").join("weather"),
    ] {
        for entry in std::fs::read_dir(directory).ok().into_iter().flatten().filter_map(Result::ok) {
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.is_empty() || name.chars().any(|ch| matches!(ch, '/' | '\\' | '[' | ']' | '=')) {
                continue;
            }
            let path = entry.path();
            let preview = [
                "preview.png", "preview.jpg", "preview.jpeg", "preview.webp",
                "screenshot.png", "screenshot.jpg", "thumb.png",
            ].iter().map(|file| path.join(file)).find(|candidate| candidate.is_file());
            previews.entry(name.to_ascii_lowercase()).or_insert(preview);
        }
    }
    previews
}

fn default_weather_options() -> Vec<String> {
    vec![
        "3_clear".into(), "4_mid_clear".into(), "5_heavy_clouds".into(),
        "6_light_rain".into(), "8_thunderstorm".into(),
    ]
}

fn scan_weather_options(root: &std::path::Path) -> Vec<String> {
    let directories = [
        root.join("content").join("weather"),
        root.join("extension").join("weather"),
    ];
    let mut options = Vec::new();
    for directory in directories {
        for entry in std::fs::read_dir(directory).ok().into_iter().flatten().filter_map(Result::ok) {
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else { continue; };
            if name.is_empty() || name.chars().any(|ch| matches!(ch, '/' | '\\' | '[' | ']' | '=')) {
                continue;
            }
            if !options.iter().any(|value: &String| value.eq_ignore_ascii_case(&name)) {
                options.push(name);
            }
        }
    }
    options.sort_by_key(|name| name.to_ascii_lowercase());
    options
}

fn weather_label(value: &str) -> &str {
    match value {
        "Clear" | "3_clear" => "Clear",
        "Few clouds" | "Mid clear" | "4_mid_clear" => "Few clouds",
        "Heavy clouds" | "5_heavy_clouds" => "Heavy clouds",
        "Light rain" | "6_light_rain" => "Light rain",
        "Thunderstorm" | "8_thunderstorm" => "Thunderstorm",
        other => other,
    }
}

fn weather_option_available(options: &[String], value: &str) -> bool {
    options.iter().any(|option| {
        option.eq_ignore_ascii_case(value) || weather_label(option).eq_ignore_ascii_case(value)
    })
}

fn shuffled_indices(length: usize, seed: usize) -> Vec<usize> {
    let mut indices = (0..length).collect::<Vec<_>>();
    let mut state = (seed as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    if state == 0 {
        state = 0xA076_1D64_78BD_642F;
    }
    for index in (1..indices.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let swap_index = (state as usize) % (index + 1);
        indices.swap(index, swap_index);
    }
    indices
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct QuickDriveOpponent {
    #[serde(default)]
    car_id: String,
    #[serde(default)]
    driver_name: String,
    #[serde(default)]
    nationality: String,
    #[serde(default)]
    skin_id: String,
    #[serde(default)]
    setup_id: String,
    #[serde(default = "default_random_skin")]
    random_skin: bool,
    #[serde(default = "default_ai_level")]
    ai_level: f32,
    #[serde(default = "default_ai_level")]
    aggression: f32,
    #[serde(default)]
    ballast: f32,
    #[serde(default)]
    restrictor: f32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct QuickDrivePreset {
    name: String,
    selected_car: String,
    selected_skin: String,
    selected_track: String,
    selected_layout: String,
    #[serde(default)]
    setup: String,
    #[serde(default = "default_driver_name")]
    driver_name: String,
    #[serde(default)]
    driver_nationality: String,
    session: usize,
    #[serde(default = "default_race_laps")]
    laps: u32,
    #[serde(default = "default_session_duration")]
    session_duration: f32,
    #[serde(default = "default_weekend_practice_duration")]
    weekend_practice_duration: f32,
    #[serde(default = "default_weekend_qualifying_duration")]
    weekend_qualifying_duration: f32,
    #[serde(default = "default_ai_level")]
    ai_level: f32,
    #[serde(default = "default_ai_level_min")]
    ai_level_min: f32,
    #[serde(default = "default_aggression_min")]
    aggression_min: f32,
    #[serde(default = "default_jump_start_penalty")]
    jump_start_penalty: String,
    #[serde(default)]
    manual_grid: bool,
    #[serde(default)]
    random_starting_position: bool,
    #[serde(default)]
    opponents_grid: Vec<QuickDriveOpponent>,
    #[serde(default)]
    ghost_car: bool,
    #[serde(default)]
    do_not_record_ghost: bool,
    #[serde(default = "default_ghost_advantage")]
    ghost_advantage: f32,
    time: f32,
    temperature: f32,
    wind_speed: f32,
    #[serde(default = "default_wind_speed_min")]
    wind_speed_min: Option<f32>,
    #[serde(default = "default_wind_speed_max")]
    wind_speed_max: Option<f32>,
    #[serde(default)]
    random_wind_speed: bool,
    wind_direction: f32,
    #[serde(default)]
    random_temperature: bool,
    #[serde(default)]
    custom_road_temperature: bool,
    #[serde(default = "default_road_temperature")]
    road_temperature: Option<f32>,
    ballast: f32,
    restrictor: f32,
    opponents: f32,
    position: f32,
    aggression: f32,
    density: f32,
    weather: String,
    #[serde(default)]
    random_weather: bool,
    track_state: String,
    #[serde(default = "default_track_session_start")]
    track_session_start: Option<f32>,
    #[serde(default = "default_track_session_transfer")]
    track_session_transfer: Option<f32>,
    #[serde(default = "default_track_randomness")]
    track_randomness: Option<f32>,
    #[serde(default = "default_track_lap_gain")]
    track_lap_gain: Option<f32>,
    start_from: String,
    penalties: bool,
    abs: bool,
    traction_control: bool,
    #[serde(default = "default_abs_mode")]
    abs_mode: Option<u8>,
    #[serde(default = "default_traction_control_mode")]
    traction_control_mode: Option<u8>,
    auto_clutch: bool,
    fuel: bool,
    tyre_wear: bool,
    damage: bool,
    #[serde(default = "default_damage_multiplier")]
    damage_multiplier: Option<f32>,
    tyre_blankets: bool,
    specific_controls: bool,
    custom_data: bool,
    extended_physics: bool,
    #[serde(default)]
    controls_preset: String,
    #[serde(default)]
    ideal_line: bool,
    #[serde(default)]
    auto_blip: bool,
    #[serde(default)]
    stability_control: f32,
    #[serde(default)]
    auto_brake: bool,
    #[serde(default)]
    auto_shifter: bool,
    #[serde(default = "default_slipstream")]
    slipstream: bool,
    #[serde(default)]
    random_time: bool,
    #[serde(default = "default_time_multiplier")]
    time_multiplier: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DriveTab { Car, Track, Conditions, Opponents, Assists, Weather }

pub struct GcLauncherApp {
    installation: Option<AcInstallation>, cars_cache: Arc<Vec<crate::core::content::ContentEntry>>, tracks_cache: Arc<Vec<crate::core::content::ContentEntry>>, status: String, page: Page,
    settings_page: SettingsPage, drive_tab: DriveTab, content_tab: usize, weather_tab: usize, showroom_tab: usize, apps_tab: usize, downloads_tab: usize, csp_category: usize, car_detail_tab: usize, track_detail_tab: usize, cars_filter: usize, tracks_filter: usize, cars_sort: usize, tracks_sort: usize, cars_search: String, tracks_search: String, section_search: String, favorite_items: Vec<String>,
    search: String, selected_car: String, selected_skin: String, selected_track: String, selected_layout: String, selected_showroom: String,
    drive_driver_name: String, drive_driver_nationality: String, drive_setup: String,
    session: usize, show_advanced: bool, show_disabled_content: bool,
    drive_abs_mode: u8, drive_tc_mode: u8, auto_clutch: bool, fuel: bool, tyre_wear: bool,
    drive_ideal_line: bool, drive_auto_blip: bool, drive_stability_control: f32,
    drive_auto_brake: bool, drive_auto_shifter: bool, drive_slipstream: bool,
    damage: bool, drive_damage_multiplier: f32, weather_fx: bool, rain_fx: bool, fullscreen: bool, vsync: bool,
    video_resolution: String, video_antialiasing: String, video_anisotropic: String, video_reflections: String, video_shadows: String,
    audio_output: String, audio_master_volume: f32, audio_engine_volume: f32, audio_tyre_volume: f32,
    audio_environment_volume: f32, audio_interface_volume: f32,
    ui_scale: f32, status_message: String,
    drive_time: f32, drive_random_time: bool, drive_time_multiplier: f32,
    drive_temperature: f32, drive_random_temperature: bool, drive_road_temperature: f32,
    drive_custom_road_temperature: bool, drive_wind_speed: f32, drive_wind_speed_min: f32,
    drive_wind_speed_max: f32, drive_random_wind_speed: bool, drive_wind_direction: f32,
    drive_ballast: f32, drive_restrictor: f32, drive_opponents: f32, drive_position: f32,
    drive_aggression: f32, drive_density: f32, drive_weather: String, drive_random_weather: bool, drive_track_state: String,
    drive_track_session_start: f32, drive_track_session_transfer: f32,
    drive_track_randomness: f32, drive_track_lap_gain: f32,
    drive_laps: u32, drive_session_duration: f32, drive_weekend_practice_duration: f32,
    drive_weekend_qualifying_duration: f32, drive_ai_level: f32, drive_ai_level_min: f32,
    drive_aggression_min: f32, drive_jump_start_penalty: String,
    drive_ghost_car: bool, drive_do_not_record_ghost: bool, drive_ghost_advantage: f32,
    drive_manual_grid: bool, drive_random_position: bool, drive_opponents_grid: Vec<QuickDriveOpponent>,
    drive_penalties: bool, drive_specific_controls: bool, drive_tyre_blankets: bool,
    drive_use_custom_data: bool, drive_extended_physics: bool, drive_start_from: String,
    drive_controls_preset: String, controls_preset_options: Vec<String>,
    drive_presets: Vec<QuickDrivePreset>, selected_drive_preset: Option<usize>, drive_preset_name: String,
    preview_textures: HashMap<PathBuf, egui::TextureHandle>, preview_failures: HashSet<PathBuf>,
    preview_path_cache: HashMap<String, Option<PathBuf>>,
    setup_cache: HashMap<String, Arc<Vec<String>>>,
    weather_options: Arc<Vec<String>>,
    weather_preview_cache: Arc<HashMap<String, Option<PathBuf>>>,
    preview_tx: mpsc::Sender<(PathBuf, Option<egui::ColorImage>)>,
    preview_rx: mpsc::Receiver<(PathBuf, Option<egui::ColorImage>)>,
    pending_previews: HashSet<PathBuf>,
    preview_active: Arc<AtomicUsize>,
    content_scan_tx: mpsc::Sender<ContentScanResult>,
    content_scan_rx: mpsc::Receiver<ContentScanResult>,
    content_scan_generation: u64,
    preview_last_used: HashMap<PathBuf, u64>,
    preview_clock: u64,
    showroom_cache: Arc<Vec<(String, PathBuf, Option<PathBuf>)>>,
    app_cache: Arc<Vec<(String, String, PathBuf, usize, Option<PathBuf>)>>,
    running_game: Option<Child>,
    race_ini_restore: Option<RaceIniRestore>,
    car_data_restore: Option<CarDataRestore>,
}

impl GcLauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        let (installation, status) = match ac_root::detect() {
            Some(found) => (Some(found), "Instalação do Assetto Corsa detectada".to_owned()),
            None => (None, "Assetto Corsa não detectado nesta pasta".to_owned()),
        };
        let (cars_cache, tracks_cache) = (Arc::new(Vec::new()), Arc::new(Vec::new()));
        let weather_options = Arc::new(default_weather_options());
        let weather_preview_cache = Arc::new(HashMap::new());
        let (preview_tx, preview_rx) = mpsc::channel();
        let (content_scan_tx, content_scan_rx) = mpsc::channel();
        let content_scan_generation = u64::from(installation.is_some());
        if let Some(found) = installation.as_ref() {
            let root = found.root.clone();
            let sender = content_scan_tx.clone();
            let generation = content_scan_generation;
            std::thread::spawn(move || {
                let cars = crate::core::content::scan_cars(&root.join("content").join("cars"));
                let tracks = crate::core::content::scan_tracks(&root.join("content").join("tracks"));
                let weather = scan_weather_options(&root);
                let weather_previews = scan_weather_previews(&root);
                let controls = scan_controls_presets();
                let showrooms = scan_showrooms(&root);
                let apps = scan_applications(&root);
                let _ = sender.send((generation, cars, tracks, weather, weather_previews, controls, showrooms, apps));
            });
        }
        let controls_preset_options = Vec::new();
        let game_profile = crate::core::game_config::user_profile_directory().ok();
        let loaded_video = game_profile.as_ref()
            .and_then(|profile| crate::core::game_config::read_video_settings(profile).ok().flatten());
        let loaded_audio = game_profile.as_ref()
            .and_then(|profile| crate::core::game_config::read_audio_settings(profile).ok().flatten());
        let loaded_weather_fx = installation.as_ref().zip(game_profile.as_ref())
            .and_then(|(installation, profile)| crate::core::game_config::read_csp_enabled(&installation.root, profile, "weather_fx.ini").ok().flatten());
        let loaded_rain_fx = installation.as_ref().zip(game_profile.as_ref())
            .and_then(|(installation, profile)| crate::core::game_config::read_csp_enabled(&installation.root, profile, "rain_fx.ini").ok().flatten());
        let saved_value = |key: &str| cc.storage.and_then(|storage| storage.get_string(key));
        let saved_session = saved_value("gc.session").and_then(|value| value.parse::<usize>().ok()).unwrap_or(0).min(8);
        let drive_presets = saved_value("gc.drive_presets").and_then(|value| serde_json::from_str::<Vec<QuickDrivePreset>>(&value).ok()).unwrap_or_default();
        let selected_drive_preset = saved_value("gc.selected_drive_preset")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|index| *index < drive_presets.len());
        let drive_preset_name = selected_drive_preset
            .and_then(|index| drive_presets.get(index))
            .map(|preset| preset.name.clone())
            .unwrap_or_default();
        let saved_f32 = |key: &str, default: f32| saved_value(key).and_then(|value| value.parse::<f32>().ok()).unwrap_or(default);
        let saved_bool = |key: &str, default: bool| saved_value(key).and_then(|value| value.parse::<bool>().ok()).unwrap_or(default);
        let saved_weather = saved_value("gc.drive_weather").unwrap_or_else(|| "3_clear".into());
        // Preserve the user's saved weather while the installed presets are
        // being indexed in the background. The result is validated when scanning ends.
        let drive_weather = saved_weather;
        let saved_wind_speed = saved_f32("gc.drive_wind_speed", 4.0).clamp(0.0, 35.0);
        let drive_wind_speed_min = saved_f32("gc.drive_wind_speed_min", saved_wind_speed).clamp(0.0, 35.0);
        let drive_wind_speed_max = saved_f32("gc.drive_wind_speed_max", saved_wind_speed).clamp(drive_wind_speed_min, 35.0);
        let drive_track_state = saved_value("gc.drive_track_state").unwrap_or_else(|| "Optimum".into());
        let (_, track_start_default, track_transfer_default, track_randomness_default, track_lap_gain_default) =
            quick_drive::track_properties(&drive_track_state);
        let drive_manual_grid = saved_bool("gc.drive_manual_grid", false);
        let drive_opponents_grid = saved_value("gc.drive_opponents_grid")
            .and_then(|value| serde_json::from_str::<Vec<QuickDriveOpponent>>(&value).ok())
            .unwrap_or_default();
        let drive_opponents = if drive_manual_grid {
            drive_opponents_grid.len().min(29) as f32
        } else {
            saved_f32("gc.drive_opponents", 19.0)
                .clamp(if matches!(saved_session, 0 | 1) { 0.0 } else { 1.0 }, 29.0)
        };
        Self {
            installation, cars_cache, tracks_cache, showroom_cache: Arc::new(Vec::new()), app_cache: Arc::new(Vec::new()), weather_preview_cache, content_scan_generation, preview_last_used: HashMap::new(), preview_clock: 0, status, page: Page::Drive, settings_page: SettingsPage::General,
            drive_tab: DriveTab::Conditions, content_tab: 0, weather_tab: 0, showroom_tab: 0, apps_tab: 0, downloads_tab: 0, csp_category: 0, car_detail_tab: 0, track_detail_tab: 0, cars_filter: 0, tracks_filter: 0, cars_sort: 0, tracks_sort: 0, cars_search: String::new(), tracks_search: String::new(), section_search: String::new(), favorite_items: cc.storage.and_then(|storage| storage.get_string("gc.favorite_items")).and_then(|value| serde_json::from_str(&value).ok()).unwrap_or_default(), search: String::new(),
            selected_car: saved_value("gc.selected_car").unwrap_or_else(|| "ks_ferrari_sf15t".into()),
            selected_skin: saved_value("gc.selected_skin").unwrap_or_else(|| "default".into()),
            selected_track: saved_value("gc.selected_track").unwrap_or_else(|| "ks_barcelona".into()),
            selected_layout: saved_value("gc.selected_layout").unwrap_or_else(|| "Grand Prix".into()), selected_showroom: saved_value("gc.selected_showroom").unwrap_or_else(|| "Default showroom".into()), session: saved_session,
            drive_driver_name: saved_value("gc.drive_driver_name").unwrap_or_else(default_driver_name),
            drive_driver_nationality: saved_value("gc.drive_driver_nationality").unwrap_or_default(),
            drive_setup: saved_value("gc.drive_setup").unwrap_or_default(),
            show_advanced: saved_bool("gc.show_advanced", false),
            show_disabled_content: saved_bool("gc.show_disabled_content", false),
            drive_abs_mode: saved_value("gc.drive_abs_mode").and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(if saved_bool("gc.enable_abs", false) { 1 } else { 0 }).min(2),
            drive_tc_mode: saved_value("gc.drive_tc_mode").and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(if saved_bool("gc.enable_tc", false) { 1 } else { 0 }).min(2),
            auto_clutch: saved_bool("gc.auto_clutch", false), fuel: saved_bool("gc.fuel", true),
            tyre_wear: saved_bool("gc.tyre_wear", true), damage: saved_bool("gc.damage", true),
            drive_damage_multiplier: saved_f32("gc.drive_damage_multiplier", 100.0).clamp(0.0, 1000.0),
            drive_ideal_line: saved_bool("gc.drive_ideal_line", false),
            drive_auto_blip: saved_bool("gc.drive_auto_blip", false),
            drive_stability_control: saved_f32("gc.drive_stability_control", 0.0).clamp(0.0, 100.0),
            drive_auto_brake: saved_bool("gc.drive_auto_brake", false),
            drive_auto_shifter: saved_bool("gc.drive_auto_shifter", false),
            drive_slipstream: saved_bool("gc.drive_slipstream", true),
            weather_fx: loaded_weather_fx.unwrap_or_else(|| saved_bool("gc.weather_fx", true)),
            rain_fx: loaded_rain_fx.unwrap_or_else(|| saved_bool("gc.rain_fx", false)),
            fullscreen: saved_bool("gc.fullscreen", loaded_video.as_ref().map(|settings| settings.fullscreen).unwrap_or(false)),
            vsync: saved_bool("gc.vsync", loaded_video.as_ref().map(|settings| settings.vsync).unwrap_or(true)),
            video_resolution: saved_value("gc.video_resolution").unwrap_or_else(|| loaded_video.as_ref()
                .map(|settings| format!("{} × {}", settings.width, settings.height))
                .unwrap_or_else(|| "1600 × 900".into())),
            video_antialiasing: saved_value("gc.video_antialiasing").unwrap_or_else(|| match loaded_video.as_ref().map(|settings| settings.antialiasing).unwrap_or(4) {
                2 => "2x", 4 => "4x", 8 => "8x", _ => "Desativado",
            }.into()),
            video_anisotropic: saved_value("gc.video_anisotropic").unwrap_or_else(|| match loaded_video.as_ref().map(|settings| settings.anisotropic).unwrap_or(8) {
                4 => "4x", 8 => "8x", 16 => "16x", _ => "Desativado",
            }.into()),
            video_reflections: saved_value("gc.video_reflections").unwrap_or_else(|| {
                let size = loaded_video.as_ref().map(|settings| settings.cubemap_size).unwrap_or(512);
                format!("{size} × {size}")
            }),
            video_shadows: saved_value("gc.video_shadows").unwrap_or_else(|| match loaded_video.as_ref().map(|settings| settings.shadow_map_size).unwrap_or(2048) {
                1024 => "Baixo", 4096 => "Alto", 6144 | 8192 => "Ultra", _ => "Médio",
            }.into()),
            audio_output: saved_value("gc.audio_output").unwrap_or_else(|| "Padrão do sistema".into()),
            audio_master_volume: saved_f32("gc.audio_master_volume", loaded_audio.as_ref().map(|settings| settings.master).unwrap_or(80.0)).clamp(0.0, 100.0),
            audio_engine_volume: saved_f32("gc.audio_engine_volume", loaded_audio.as_ref().map(|settings| settings.engine).unwrap_or(85.0)).clamp(0.0, 100.0),
            audio_tyre_volume: saved_f32("gc.audio_tyre_volume", loaded_audio.as_ref().map(|settings| settings.tyres).unwrap_or(75.0)).clamp(0.0, 100.0),
            audio_environment_volume: saved_f32("gc.audio_environment_volume", loaded_audio.as_ref().map(|settings| settings.environment).unwrap_or(70.0)).clamp(0.0, 100.0),
            audio_interface_volume: saved_f32("gc.audio_interface_volume", loaded_audio.as_ref().map(|settings| settings.interface).unwrap_or(65.0)).clamp(0.0, 100.0),
            ui_scale: saved_f32("gc.ui_scale", 1.0).clamp(0.8, 1.4), status_message: "GC Launcher · interface em desenvolvimento".into(),
            drive_time: saved_f32("gc.drive_time", 14.0).clamp(0.0, 23.99),
            drive_random_time: saved_bool("gc.drive_random_time", false),
            drive_time_multiplier: saved_f32("gc.drive_time_multiplier", 1.0).clamp(0.1, 60.0),
            drive_temperature: saved_f32("gc.drive_temperature", 22.0).clamp(0.0, 40.0),
            drive_random_temperature: saved_bool("gc.drive_random_temperature", false),
            drive_road_temperature: saved_f32("gc.drive_road_temperature", 31.0).clamp(0.0, 60.0),
            drive_custom_road_temperature: saved_bool("gc.drive_custom_road_temperature", false),
            drive_wind_speed: saved_wind_speed,
            drive_wind_speed_min,
            drive_wind_speed_max,
            drive_random_wind_speed: saved_bool("gc.drive_random_wind_speed", false),
            drive_wind_direction: saved_f32("gc.drive_wind_direction", 180.0),
            drive_ballast: saved_f32("gc.drive_ballast", 0.0), drive_restrictor: saved_f32("gc.drive_restrictor", 0.0),
            drive_opponents, drive_position: saved_f32("gc.drive_position", 1.0),
            drive_aggression: saved_f32("gc.drive_aggression", 50.0), drive_density: saved_f32("gc.drive_density", 80.0),
            drive_laps: saved_value("gc.drive_laps").and_then(|value| value.parse::<u32>().ok()).unwrap_or(5).clamp(1, 100),
            drive_session_duration: saved_f32("gc.drive_session_duration", 20.0).clamp(1.0, 180.0),
            drive_weekend_practice_duration: saved_f32("gc.drive_weekend_practice_duration", 10.0).clamp(1.0, 180.0),
            drive_weekend_qualifying_duration: saved_f32("gc.drive_weekend_qualifying_duration", 15.0).clamp(1.0, 180.0),
            drive_ai_level: saved_f32("gc.drive_ai_level", 90.0).clamp(0.0, 100.0),
            drive_ai_level_min: saved_f32("gc.drive_ai_level_min", 85.0).clamp(0.0, 100.0),
            drive_aggression_min: saved_f32("gc.drive_aggression_min", 0.0).clamp(0.0, 100.0),
            drive_jump_start_penalty: saved_value("gc.drive_jump_start_penalty").unwrap_or_else(default_jump_start_penalty),
            drive_ghost_car: saved_bool("gc.drive_ghost_car", false),
            drive_do_not_record_ghost: saved_bool("gc.drive_do_not_record_ghost", false),
            drive_ghost_advantage: saved_f32("gc.drive_ghost_advantage", 0.5).clamp(0.0, 5.0),
            drive_manual_grid,
            drive_random_position: saved_bool("gc.drive_random_position", false),
            drive_opponents_grid,
            drive_weather,
            drive_random_weather: saved_bool("gc.drive_random_weather", false),
            drive_track_state,
            drive_track_session_start: saved_f32("gc.drive_track_session_start", track_start_default as f32).clamp(0.0, 100.0),
            drive_track_session_transfer: saved_f32("gc.drive_track_session_transfer", track_transfer_default as f32).clamp(0.0, 100.0),
            drive_track_randomness: saved_f32("gc.drive_track_randomness", track_randomness_default as f32).clamp(0.0, 10.0),
            drive_track_lap_gain: saved_f32("gc.drive_track_lap_gain", track_lap_gain_default as f32).clamp(0.0, 1000.0),
            drive_penalties: saved_bool("gc.drive_penalties", true), drive_specific_controls: saved_bool("gc.drive_specific_controls", false),
            drive_tyre_blankets: saved_bool("gc.drive_tyre_blankets", false),
            drive_use_custom_data: saved_bool("gc.drive_use_custom_data", true),
            drive_extended_physics: saved_bool("gc.drive_extended_physics", false),
            drive_start_from: saved_value("gc.drive_start_from").unwrap_or_else(|| "Pits".into()),
            drive_controls_preset: saved_value("gc.drive_controls_preset").unwrap_or_default(),
            controls_preset_options,
            drive_presets,
            selected_drive_preset,
            drive_preset_name,
            preview_textures: HashMap::new(), preview_failures: HashSet::new(), preview_path_cache: HashMap::new(), setup_cache: HashMap::new(),
            weather_options, preview_tx, preview_rx, pending_previews: HashSet::new(), preview_active: Arc::new(AtomicUsize::new(0)), content_scan_tx, content_scan_rx,
            running_game: None, race_ini_restore: None, car_data_restore: None,
        }
    }

    fn refresh_detection(&mut self) {
        self.setup_cache.clear();
        self.preview_path_cache.clear();
        self.preview_textures.clear();
        self.preview_failures.clear();
        self.pending_previews.clear();
        self.preview_last_used.clear();
        self.content_scan_generation = self.content_scan_generation.wrapping_add(1).max(1);
        self.installation = ac_root::detect();
        self.showroom_cache = Arc::new(Vec::new());
        self.app_cache = Arc::new(Vec::new());
        self.weather_preview_cache = Arc::new(HashMap::new());
        if let Some(installation) = &self.installation {
            self.cars_cache = Arc::new(Vec::new());
            self.tracks_cache = Arc::new(Vec::new());
            let root = installation.root.clone();
            let sender = self.content_scan_tx.clone();
            let generation = self.content_scan_generation;
            std::thread::spawn(move || {
                let cars = crate::core::content::scan_cars(&root.join("content").join("cars"));
                let tracks = crate::core::content::scan_tracks(&root.join("content").join("tracks"));
                let weather = scan_weather_options(&root);
                let weather_previews = scan_weather_previews(&root);
                let controls = scan_controls_presets();
                let showrooms = scan_showrooms(&root);
                let apps = scan_applications(&root);
                let _ = sender.send((generation, cars, tracks, weather, weather_previews, controls, showrooms, apps));
            });
            self.status = "Instalação detectada · indexando conteúdo em segundo plano".into();
        } else {
            self.cars_cache = Arc::new(Vec::new());
            self.tracks_cache = Arc::new(Vec::new());
            self.weather_options = Arc::new(default_weather_options());
            self.controls_preset_options.clear();
            self.status = "Assetto Corsa não detectado nesta pasta".into();
        }
        if !weather_option_available(&self.weather_options, &self.drive_weather) {
            self.drive_weather = self.weather_options.first().cloned().unwrap_or_else(|| "3_clear".into());
        }
        self.status_message = self.status.clone();
    }

    fn apply_video_settings(&mut self) {
        use crate::core::game_config::VideoSettings;
        let profile = match crate::core::game_config::user_profile_directory() {
            Ok(profile) => profile,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        let dimensions = self.video_resolution.split('×').collect::<Vec<_>>();
        let parsed = dimensions.first().and_then(|width| width.trim().parse::<u32>().ok())
            .zip(dimensions.get(1).and_then(|height| height.trim().parse::<u32>().ok()));
        let Some((width, height)) = parsed else {
            self.status_message = "Resolução inválida. Selecione uma opção da lista.".into();
            return;
        };
        let antialiasing = match self.video_antialiasing.as_str() {
            "2x" => 2, "4x" => 4, "8x" => 8, _ => 0,
        };
        let anisotropic = match self.video_anisotropic.as_str() {
            "4x" => 4, "8x" => 8, "16x" => 16, _ => 0,
        };
        let shadow_map_size = match self.video_shadows.as_str() {
            "Baixo" => 1024, "Alto" => 4096, "Ultra" => 6144, _ => 2048,
        };
        let cubemap_size = self.video_reflections.split('×').next()
            .and_then(|value| value.trim().parse::<u32>().ok())
            .unwrap_or(512);
        let settings = VideoSettings {
            width, height,
            fullscreen: self.fullscreen,
            vsync: self.vsync,
            anisotropic,
            antialiasing,
            shadow_map_size,
            cubemap_size,
        };
        match crate::core::game_config::write_video_settings(&profile, &settings) {
            Ok(path) => self.status_message = format!("Configurações de vídeo gravadas em {}. O backup original foi preservado.", path.display()),
            Err(error) => self.status_message = format!("Falha ao aplicar vídeo: {error}"),
        }
    }

    fn apply_audio_settings(&mut self) {
        use crate::core::game_config::AudioSettings;
        let profile = match crate::core::game_config::user_profile_directory() {
            Ok(profile) => profile,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        let settings = AudioSettings {
            master: self.audio_master_volume,
            engine: self.audio_engine_volume,
            tyres: self.audio_tyre_volume,
            environment: self.audio_environment_volume,
            interface: self.audio_interface_volume,
        };
        match crate::core::game_config::write_audio_settings(&profile, &settings) {
            Ok(path) => self.status_message = format!("Níveis de áudio gravados em {}. O backup original foi preservado.", path.display()),
            Err(error) => self.status_message = format!("Falha ao aplicar áudio: {error}"),
        }
    }

    fn restore_game_config(&mut self, filename: &str) {
        let profile = match crate::core::game_config::user_profile_directory() {
            Ok(profile) => profile,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        match crate::core::game_config::restore_backup(&profile, filename) {
            Ok(()) => self.status_message = format!("Configuração original de {filename} restaurada."),
            Err(error) => self.status_message = format!("Falha ao restaurar {filename}: {error}"),
        }
    }

    fn apply_csp_toggle(&mut self, filename: &str, enabled: bool) {
        let Some(installation) = self.installation.as_ref() else {
            self.status_message = "Instalação do Assetto Corsa não detectada.".into();
            return;
        };
        let root = installation.root.clone();
        let profile = match crate::core::game_config::user_profile_directory() {
            Ok(profile) => profile,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        match crate::core::game_config::write_csp_enabled(&root, &profile, filename, enabled) {
            Ok(path) => self.status_message = format!("{} aplicado em {}. O original foi preservado em backup.", filename, path.display()),
            Err(error) => self.status_message = format!("Falha ao aplicar {filename}: {error}"),
        }
    }

    fn restore_csp_toggle(&mut self, filename: &str) {
        let Some(installation) = self.installation.as_ref() else {
            self.status_message = "Instalação do Assetto Corsa não detectada.".into();
            return;
        };
        let root = installation.root.clone();
        let profile = match crate::core::game_config::user_profile_directory() {
            Ok(profile) => profile,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        match crate::core::game_config::restore_csp_backup(&root, &profile, filename) {
            Ok(path) => {
                self.status_message = format!("Configuração original restaurada: {}.", path.display());
                if filename == "weather_fx.ini" { self.weather_fx = crate::core::game_config::read_csp_enabled(&root, &profile, filename).ok().flatten().unwrap_or(self.weather_fx); }
                if filename == "rain_fx.ini" { self.rain_fx = crate::core::game_config::read_csp_enabled(&root, &profile, filename).ok().flatten().unwrap_or(self.rain_fx); }
            }
            Err(error) => self.status_message = format!("Falha ao restaurar {filename}: {error}"),
        }
    }

    fn cached_setups_for_car(&mut self, car_id: &str, track_id: &str) -> Arc<Vec<String>> {
        let key = format!("{car_id}/{track_id}");
        if let Some(setups) = self.setup_cache.get(&key) {
            return Arc::clone(setups);
        }
        let setups = Arc::new(self.available_setups_for_car(car_id, track_id));
        self.setup_cache.insert(key, Arc::clone(&setups));
        setups
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, page: Page, icon: &str, label: &str) {
        let selected = self.page == page;
        let fill = if selected { Color32::from_rgb(43, 83, 116) } else { Color32::TRANSPARENT };
        let response = egui::Frame::none().fill(fill).rounding(5.0).inner_margin(egui::Margin::symmetric(9.0, 7.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).color(if selected { ACCENT } else { MUTED }).size(15.0));
                ui.label(RichText::new(label).color(if selected { Color32::WHITE } else { TEXT }).size(13.0));
            });
        }).response;
        if response.interact(egui::Sense::click()).clicked() { self.page = page; }
    }

    fn section(ui: &mut egui::Ui, name: &str) {
        ui.add_space(12.0);
        ui.label(RichText::new(name.to_uppercase()).size(10.0).strong().color(MUTED));
        ui.add_space(4.0);
    }

    fn header(&self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        egui::Frame::none()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .rounding(8.0)
            .inner_margin(egui::Margin::symmetric(15.0, 12.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("▎")
                            .size(31.0)
                            .strong()
                            .color(ACCENT),
                    );
                    ui.add_space(3.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("GC LAUNCHER  /  WORKSPACE")
                                .size(8.5)
                                .strong()
                                .color(ACCENT),
                        );
                        ui.add_space(2.0);
                        ui.heading(
                            RichText::new(title)
                                .size(21.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(subtitle)
                                .size(10.5)
                                .color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::Frame::none()
                            .fill(PANEL_ALT)
                            .stroke(Stroke::new(1.0, BORDER))
                            .rounding(5.0)
                            .inner_margin(egui::Margin::symmetric(9.0, 5.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("BUILD  {}", env!("CARGO_PKG_VERSION")))
                                        .size(8.5)
                                        .strong()
                                        .monospace()
                                        .color(MUTED),
                                );
                            });
                    });
                });
            });
        ui.add_space(11.0);
    }

    fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).rounding(7.0)
            .inner_margin(egui::Margin::same(13.0)).show(ui, add).inner
    }

    fn stat_card(ui: &mut egui::Ui, title: &str, value: &str, detail: &str) {
        Self::card(ui, |ui| {
            ui.label(RichText::new(title).size(11.0).color(MUTED));
            ui.add_space(4.0);
            ui.label(RichText::new(value).size(25.0).strong().color(TEXT));
            ui.label(RichText::new(detail).size(10.0).color(MUTED));
        });
    }

    fn placeholder_card(ui: &mut egui::Ui, title: &str, subtitle: &str, symbol: &str) {
        Self::card(ui, |ui| {
            ui.set_min_height(106.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(symbol).size(26.0).color(ACCENT));
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).strong().color(TEXT));
                    ui.label(RichText::new(subtitle).size(11.0).color(MUTED));
                });
            });
        });
    }

    fn home_page(&mut self, ui: &mut egui::Ui) {
        let detected = self.installation.is_some();
        let car_count = self.cars_cache.len();
        let track_count = self.tracks_cache.len();
        let selected_car = self.cars_cache.iter()
            .find(|entry| entry.id == self.selected_car)
            .cloned();
        let selected_track = self.tracks_cache.iter()
            .find(|entry| entry.id == self.selected_track)
            .cloned();
        let car_preview = selected_car.as_ref().and_then(|entry| entry.preview_path.clone());
        let track_preview = selected_track.as_ref().and_then(|entry| entry.preview_path.clone());
        let car_name = selected_car.as_ref()
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| "Nenhum carro selecionado".into());
        let track_name = selected_track.as_ref()
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| "Nenhuma pista selecionada".into());
        let csp = self.installation.as_ref().is_some_and(|installation| installation.has_csp);
        let all_favorites = self.cars_cache.iter()
            .filter(|entry| self.favorite_items.contains(&entry.id))
            .map(|entry| (true, entry.id.clone(), entry.name.clone(), entry.preview_path.clone()))
            .chain(
                self.tracks_cache.iter()
                    .filter(|entry| self.favorite_items.contains(&entry.id))
                    .map(|entry| (false, entry.id.clone(), entry.name.clone(), entry.preview_path.clone()))
            )
            .collect::<Vec<_>>();
        let favorite_count = all_favorites.len();
        let favorites = all_favorites.into_iter().take(8).collect::<Vec<_>>();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("GC LAUNCHER  /  OVERVIEW").size(9.0).strong().color(ACCENT));
                ui.heading(RichText::new("Central de controle").size(24.0).strong().color(TEXT));
                ui.label(RichText::new("Biblioteca, instalação e preparação da próxima sessão.").size(11.0).color(MUTED));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("↻  Atualizar biblioteca").clicked() {
                    self.refresh_detection();
                }
                ui.label(RichText::new(format!("BUILD {}", env!("CARGO_PKG_VERSION"))).size(9.0).color(MUTED));
            });
        });
        ui.add_space(13.0);

        egui::Frame::none()
            .fill(Color32::from_rgb(29, 43, 56))
            .stroke(Stroke::new(1.0, Color32::from_rgb(55, 83, 108)))
            .rounding(9.0)
            .inner_margin(egui::Margin::same(18.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("ASSETTO CORSA  /  GC LAUNCHER").size(9.0).strong().color(ACCENT));
                        ui.add_space(5.0);
                        ui.heading(
                            RichText::new("Sua próxima sessão começa aqui.")
                                .size(22.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(if detected {
                                "Instalação detectada. Escolha o conteúdo e ajuste sua experiência."
                            } else {
                                "Coloque o launcher na pasta principal do jogo, junto de acs.exe."
                            })
                            .size(10.5)
                            .color(MUTED),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.add_sized([166.0, 34.0], egui::Button::new("▶  Abrir Quick Drive").fill(ACCENT)).clicked() {
                                self.page = Page::Drive;
                                self.drive_tab = DriveTab::Conditions;
                            }
                            if ui.add_sized([142.0, 34.0], egui::Button::new("▦  Explorar conteúdo")).clicked() {
                                self.page = Page::Cars;
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("GC").size(66.0).strong().color(Color32::from_rgb(83, 132, 169)));
                    });
                });
            });
        ui.add_space(13.0);

        egui::Grid::new("home_stats")
            .num_columns(4)
            .spacing([10.0, 10.0])
            .show(ui, |ui| {
                Self::stat_card(ui, "CARROS", &car_count.to_string(), "Conteúdo indexado");
                Self::stat_card(ui, "PISTAS", &track_count.to_string(), "Circuitos encontrados");
                Self::stat_card(ui, "CUSTOM SHADERS PATCH", if csp { "Detectado" } else if detected { "Não detectado" } else { "—" }, "Extensão gráfica");
                Self::stat_card(ui, "INSTALAÇÃO", if detected { "Conectada" } else { "Pendente" }, "Estado local");
                ui.end_row();
            });
        ui.add_space(13.0);

        Self::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(RichText::new("Favoritos").size(15.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{favorite_count} SALVOS")).size(9.0).strong().color(ACCENT));
                });
            });
            ui.separator();
            if favorites.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("☆").size(26.0).color(MUTED));
                    ui.label(RichText::new("Seus carros e pistas favoritos aparecerão aqui.").size(10.0).color(MUTED));
                    ui.add_space(8.0);
                });
            } else {
                let column_count = favorites.len().min(4);
                ui.columns(column_count, |columns| {
                    for (index, (is_car, id, name, preview)) in favorites.iter().enumerate() {
                        Self::card(&mut columns[index % column_count], |ui| {
                            let preview_size = Vec2::new(ui.available_width(), 82.0);
                            self.draw_content_preview(
                                ui,
                                preview.as_ref(),
                                if *is_car { "CAR PREVIEW" } else { "TRACK PREVIEW" },
                                preview_size,
                                if *is_car { Page::Cars } else { Page::Tracks },
                            );
                            ui.add_space(5.0);
                            ui.label(RichText::new(name).strong().size(10.5).color(TEXT));
                            ui.label(RichText::new(if *is_car { "CARRO" } else { "PISTA" }).size(8.0).strong().color(MUTED));
                            ui.add_space(4.0);
                            if ui.add_sized([ui.available_width(), 25.0], egui::Button::new("Usar no Quick Drive")).clicked() {
                                if *is_car {
                                    self.selected_car = id.clone();
                                    self.drive_tab = DriveTab::Car;
                                } else {
                                    self.selected_track = id.clone();
                                    self.drive_tab = DriveTab::Track;
                                }
                                self.page = Page::Drive;
                            }
                        });
                    }
                });
            }
        });
        ui.add_space(13.0);

        ui.columns(2, |columns| {
            Self::card(&mut columns[0], |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("Sessão preparada").size(15.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("QUICK DRIVE").size(9.0).strong().color(ACCENT));
                    });
                });
                ui.separator();
                ui.columns(2, |previews| {
                    previews[0].label(RichText::new("CARRO").size(9.0).strong().color(MUTED));
                    let preview_size = Vec2::new(previews[0].available_width(), 100.0);
                    self.draw_content_preview(&mut previews[0], car_preview.as_ref(), "CAR PREVIEW", preview_size, Page::Cars);
                    previews[0].label(RichText::new(&car_name).strong().size(11.0).color(TEXT));

                    previews[1].label(RichText::new("PISTA").size(9.0).strong().color(MUTED));
                    let preview_size = Vec2::new(previews[1].available_width(), 100.0);
                    self.draw_content_preview(&mut previews[1], track_preview.as_ref(), "TRACK PREVIEW", preview_size, Page::Tracks);
                    previews[1].label(RichText::new(&track_name).strong().size(11.0).color(TEXT));
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    info_row(ui, "Sessão", match self.session {
                        0 => "Treino",
                        1 => "Classificação",
                        2 => "Corrida",
                        3 => "Hotlap",
                        4 => "Track Day",
                        5 => "Drift",
                        6 => "Drag",
                        7 => "Time Attack",
                        8 => "Race Weekend",
                        _ => "Personalizada",
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Alterar sessão").clicked() {
                            self.page = Page::Drive;
                        }
                    });
                });
            });

            Self::card(&mut columns[1], |ui| {
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("Instalação do jogo").size(15.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(if detected { "● CONECTADA" } else { "○ DESCONECTADA" })
                                .size(9.0)
                                .strong()
                                .color(if detected { GREEN } else { Color32::from_rgb(225, 166, 83) }),
                        );
                    });
                });
                ui.separator();
                if let Some(installation) = &self.installation {
                    ui.label(RichText::new("DIRETÓRIO PRINCIPAL").size(9.0).strong().color(MUTED));
                    ui.label(
                        RichText::new(installation.root.display().to_string())
                            .size(9.5)
                            .monospace()
                            .color(TEXT),
                    );
                    ui.add_space(8.0);
                    info_row(ui, "Executável", &installation.executable.file_name().unwrap_or_default().to_string_lossy());
                    info_row(ui, "Custom Shaders Patch", if installation.has_csp { "Detectado" } else { "Não detectado" });
                    info_row(ui, "Versão do CSP", installation.csp_version.as_deref().unwrap_or("Não identificada"));
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new("Assetto Corsa não detectado").strong().size(13.0));
                        ui.label(RichText::new("O launcher precisa estar na pasta que contém acs.exe.").size(10.0).color(MUTED));
                        ui.add_space(7.0);
                        if ui.button("Tentar novamente").clicked() {
                            self.refresh_detection();
                        }
                        ui.add_space(10.0);
                    });
                }
                ui.add_space(7.0);
                ui.separator();
                info_row(ui, "Biblioteca de carros", &car_count.to_string());
                info_row(ui, "Biblioteca de pistas", &track_count.to_string());
            });
        });
        ui.add_space(13.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new("ACESSO RÁPIDO").size(9.0).strong().color(MUTED));
            ui.label(RichText::new("Áreas principais do launcher").size(9.0).color(MUTED));
        });
        ui.add_space(7.0);
        ui.columns(4, |columns| {
            for (index, (symbol, title, description, page)) in [
                ("▣", "Carros", "Veículos e skins", Page::Cars),
                ("▤", "Pistas", "Circuitos e layouts", Page::Tracks),
                ("☼", "Clima", "WeatherFX e presets", Page::Weather),
                ("⚙", "Configurações", "Launcher, jogo e CSP", Page::Settings),
            ].iter().enumerate() {
                Self::card(&mut columns[index], |ui| {
                    ui.set_min_height(91.0);
                    ui.label(RichText::new(*symbol).size(22.0).strong().color(ACCENT));
                    ui.label(RichText::new(*title).strong().size(11.0).color(TEXT));
                    ui.label(RichText::new(*description).size(9.0).color(MUTED));
                    ui.add_space(4.0);
                    if ui.add_sized([ui.available_width(), 25.0], egui::Button::new("Abrir seção")).clicked() {
                        self.page = *page;
                    }
                });
            }
        });
        ui.add_space(11.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("STATUS").size(9.0).strong().color(MUTED));
            ui.label(RichText::new(&self.status_message).size(10.0).color(TEXT));
        });
    }

    fn library_page(&mut self, ui: &mut egui::Ui, cars: bool) {
        self.header(ui, if cars { "Carros" } else { "Pistas" }, if cars { "Biblioteca de carros instalados" } else { "Biblioteca de pistas e layouts instalados" });
        let mut request_refresh = false;
        let mut requested_content_toggle: Option<(String, bool)> = None;
        egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).rounding(7.0).inner_margin(egui::Margin::symmetric(11.0, 9.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if cars {
                    ui.add_sized([ui.available_width().min(330.0), 30.0], egui::TextEdit::singleline(&mut self.cars_search).hint_text("Pesquisar carros, marcas ou IDs..."));
                } else {
                    ui.add_sized([ui.available_width().min(330.0), 30.0], egui::TextEdit::singleline(&mut self.tracks_search).hint_text("Pesquisar pistas, países ou layouts..."));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("↻").on_hover_text("Reexaminar a instalação").clicked() {
                        request_refresh = true;
                    }
                    egui::ComboBox::from_id_source(if cars { "cars_sort" } else { "tracks_sort" })
                        .selected_text(["Nome", "Identificador", "Categoria"][if cars { self.cars_sort } else { self.tracks_sort }.min(2)])
                        .width(125.0)
                        .show_ui(ui, |ui| {
                            if cars {
                                ui.selectable_value(&mut self.cars_sort, 0, "Nome");
                                ui.selectable_value(&mut self.cars_sort, 1, "Identificador");
                                ui.selectable_value(&mut self.cars_sort, 2, "Categoria");
                            } else {
                                ui.selectable_value(&mut self.tracks_sort, 0, "Nome");
                                ui.selectable_value(&mut self.tracks_sort, 1, "Identificador");
                                ui.selectable_value(&mut self.tracks_sort, 2, "Categoria");
                            }
                        });
                });
            });
        });
        if request_refresh {
            self.refresh_detection();
        }
        ui.add_space(10.0);
        let show_disabled = self.show_disabled_content;
        let mut toggle_disabled_visibility = false;
        let filter = if cars { &mut self.cars_filter } else { &mut self.tracks_filter };
        ui.horizontal(|ui| {
            ui.label(RichText::new("FILTRAR").size(8.5).strong().color(MUTED));
            ui.add_space(3.0);
            for (i, label) in ["Todos", "Oficiais", "Mods", "Favoritos", "Desativados"].iter().enumerate() {
                let selected = *filter == i;
                let button = egui::Button::new(
                    RichText::new(*label)
                        .size(9.5)
                        .strong()
                        .color(if selected { Color32::WHITE } else { MUTED }),
                )
                .fill(if selected { Color32::from_rgb(43, 83, 116) } else { PANEL })
                .stroke(if selected {
                    Stroke::new(1.0, ACCENT)
                } else {
                    Stroke::new(1.0, BORDER)
                });
                if ui.add(button).clicked() {
                    *filter = i;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if show_disabled { "Ocultar desativados" } else { "Mostrar desativados" };
                if ui.button(label).clicked() {
                    toggle_disabled_visibility = true;
                }
            });
        });
        if toggle_disabled_visibility {
            self.show_disabled_content = !self.show_disabled_content;
        }
        ui.add_space(12.0);
        let count = self.installation.as_ref().map(|a| if cars { a.car_count } else { a.track_count }).unwrap_or(0);
        let examples = if cars {
            Arc::clone(&self.cars_cache)
        } else {
            Arc::clone(&self.tracks_cache)
        };
        let query = (if cars { self.cars_search.trim() } else { self.tracks_search.trim() }).to_lowercase();
        let mut visible: Vec<_> = examples.iter().filter(|entry| {
            let matches_query = query.is_empty()
                || entry.name.to_lowercase().contains(&query)
                || entry.brand.to_lowercase().contains(&query)
                || entry.category.to_lowercase().contains(&query)
                || entry.year.to_lowercase().contains(&query)
                || entry.id.to_lowercase().contains(&query);
            let selected_filter = if cars { self.cars_filter } else { self.tracks_filter };
            let matches_filter = match selected_filter {
                0 => self.show_disabled_content || entry.enabled,
                1 => entry.id.starts_with("ks_") && (self.show_disabled_content || entry.enabled),
                2 => !entry.id.starts_with("ks_") && (self.show_disabled_content || entry.enabled),
                3 => self.favorite_items.iter().any(|favorite| favorite == &entry.id)
                    && (self.show_disabled_content || entry.enabled),
                4 => !entry.enabled,
                _ => self.show_disabled_content || entry.enabled,
            };
            matches_query && matches_filter
        }).collect();
        visible.sort_by(|a, b| match if cars { self.cars_sort } else { self.tracks_sort } {
            1 => a.id.as_str().cmp(b.id.as_str()),
            2 => a.category.as_str().cmp(b.category.as_str())
                .then_with(|| a.name.as_str().cmp(b.name.as_str())),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        let selected_for_list = if cars { self.selected_car.clone() } else { self.selected_track.clone() };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} de {count} itens", visible.len())).size(11.0).color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(if query.is_empty() { "BIBLIOTECA LOCAL" } else { "RESULTADOS DA PESQUISA" }).size(9.0).strong().color(ACCENT));
            });
        });
        ui.add_space(8.0);

        ui.columns(3, |columns| {
            for (index, entry) in visible.iter().enumerate() {
                let column_index = index % 3;
                let selected = entry.id == selected_for_list;
                let is_favorite = self.favorite_items.iter().any(|favorite| favorite == &entry.id);
                let entry_meta = if cars {
                    [entry.brand.as_str(), entry.category.as_str(), entry.year.as_str()]
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ")
                } else if entry.category.is_empty() {
                    format!("{} layouts disponíveis", entry.variants.len())
                } else {
                    format!("{} · {} layouts", entry.category, entry.variants.len())
                };
                let card_fill = if selected { Color32::from_rgb(35, 48, 61) } else { PANEL };
                let card_stroke = if selected {
                    Stroke::new(1.4, ACCENT)
                } else {
                    Stroke::new(1.0, BORDER)
                };

                egui::Frame::none()
                    .fill(card_fill)
                    .stroke(card_stroke)
                    .rounding(8.0)
                    .inner_margin(egui::Margin::same(10.0))
                    .show(&mut columns[column_index], |ui| {
                        ui.set_width(ui.available_width());
                        let preview_size = Vec2::new(ui.available_width(), 132.0);
                        self.draw_content_preview(
                            ui,
                            entry.preview_path.as_ref(),
                            if cars { "CAR PREVIEW" } else { "TRACK PREVIEW" },
                            preview_size,
                            if cars { Page::Cars } else { Page::Tracks },
                        );
                        ui.add_space(7.0);

                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                let title = ui.selectable_label(
                                    selected,
                                    RichText::new(&entry.name).strong().size(13.0).color(TEXT),
                                );
                                if title.clicked() {
                                    if cars {
                                        self.selected_car = entry.id.clone();
                                    } else {
                                        self.selected_track = entry.id.clone();
                                    }
                                    self.status_message = format!("Selecionado: {}", entry.id);
                                }
                                ui.label(
                                    RichText::new(if entry_meta.is_empty() { entry.id.as_str() } else { entry_meta.as_str() })
                                        .size(9.5)
                                        .color(MUTED),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(if is_favorite { "★" } else { "☆" })
                                    .on_hover_text(if is_favorite { "Remover dos favoritos" } else { "Adicionar aos favoritos" })
                                    .clicked()
                                {
                                    if is_favorite {
                                        self.favorite_items.retain(|favorite| favorite != &entry.id);
                                    } else {
                                        self.favorite_items.push(entry.id.clone());
                                    }
                                }
                            });
                        });

                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            let state_color = if entry.enabled {
                                GREEN
                            } else {
                                Color32::from_rgb(225, 166, 83)
                            };
                            ui.label(
                                RichText::new(if entry.enabled { "● INSTALADO" } else { "● DESATIVADO" })
                                    .size(8.0)
                                    .strong()
                                    .color(state_color),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(&entry.id).size(8.5).monospace().color(MUTED));
                            });
                        });

                        ui.add_space(7.0);
                        ui.horizontal(|ui| {
                            let button_width = ((ui.available_width() - 12.0) / 3.0).max(48.0);
                            if ui.add_sized([button_width, 27.0], egui::Button::new("Selecionar"))
                                .clicked()
                            {
                                if cars {
                                    self.selected_car = entry.id.clone();
                                } else {
                                    self.selected_track = entry.id.clone();
                                }
                                self.status_message = format!("Selecionado: {}", entry.id);
                            }
                            if ui.add_sized([button_width, 27.0], egui::Button::new("Quick Drive"))
                                .clicked()
                            {
                                if cars {
                                    self.selected_car = entry.id.clone();
                                    self.drive_tab = DriveTab::Car;
                                } else {
                                    self.selected_track = entry.id.clone();
                                    self.drive_tab = DriveTab::Track;
                                }
                                self.page = Page::Drive;
                            }
                            if ui.add_sized(
                                [ui.available_width(), 27.0],
                                egui::Button::new(if entry.enabled { "Desativar" } else { "Ativar" }),
                            ).clicked() {
                                requested_content_toggle = Some((entry.id.clone(), !entry.enabled));
                            }
                        });
                    });
                columns[column_index].add_space(10.0);
            }
        });
        if let Some((id, enabled)) = requested_content_toggle {
            if let Some(installation) = self.installation.as_ref() {
                let directory = installation.root.join("content").join(if cars { "cars" } else { "tracks" });
                match crate::core::content::set_enabled(&directory, &id, enabled) {
                    Ok(()) => {
                        self.status_message = format!(
                            "{} {} com sucesso. Atualizando biblioteca…",
                            if enabled { "Ativado" } else { "Desativado" },
                            id
                        );
                        self.refresh_detection();
                    }
                    Err(error) => {
                        self.status_message = format!("Não foi possível alterar {id}: {error}");
                    }
                }
            } else {
                self.status_message = "Conecte uma instalação do Assetto Corsa antes de alterar conteúdo.".into();
            }
        }

        ui.add_space(4.0);
        if visible.is_empty() {
            let missing_installation = self.installation.is_none();
            let no_indexed_items = count == 0 && query.is_empty();
            Self::card(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(RichText::new(if missing_installation { "◇" } else { "⌕" }).size(30.0).color(MUTED));
                    ui.heading(RichText::new(if missing_installation {
                        "Assetto Corsa não detectado"
                    } else if no_indexed_items {
                        if cars { "Nenhum carro encontrado" } else { "Nenhuma pista encontrada" }
                    } else {
                        "Nenhum resultado para esta pesquisa"
                    }).size(15.0));
                    ui.label(RichText::new(if missing_installation {
                        "O launcher precisa encontrar acs.exe na pasta do jogo."
                    } else if no_indexed_items {
                        if cars { "A pasta content/cars não contém veículos reconhecidos." } else { "A pasta content/tracks não contém pistas reconhecidas." }
                    } else {
                        "Tente outro nome, marca ou identificador."
                    }).size(10.0).color(MUTED));
                    ui.add_space(5.0);
                    if missing_installation || no_indexed_items {
                        if ui.button("↻  Tentar detectar novamente").clicked() {
                            self.refresh_detection();
                        }
                    } else if ui.button("Limpar pesquisa").clicked() {
                        if cars { self.cars_search.clear(); } else { self.tracks_search.clear(); }
                    }
                    ui.add_space(15.0);
                });
            });
        }
        ui.add_space(12.0);
        let selected_id = if cars { self.selected_car.clone() } else { self.selected_track.clone() };
        let selected_entry = examples.iter().find(|entry| entry.id == selected_id);
        let selected_preview = selected_entry.and_then(|entry| {
            if cars {
                Self::skin_preview_path(&entry.path, &self.selected_skin)
                    .or_else(|| entry.preview_path.clone())
            } else {
                Self::track_layout_preview_path(&entry.path, &self.selected_layout)
                    .or_else(|| entry.preview_path.clone())
            }
        });
        let selected_title = selected_entry
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| "Nenhum item selecionado".to_owned());
        let selected_category = selected_entry
            .map(|entry| if entry.category.is_empty() { "Categoria não informada".to_owned() } else { entry.category.clone() })
            .unwrap_or_else(|| "Aguardando seleção".to_owned());
        let selected_state = selected_entry
            .map(|entry| if entry.enabled { "● INSTALADO".to_owned() } else { "● DESATIVADO".to_owned() })
            .unwrap_or_else(|| "○ NÃO DISPONÍVEL".to_owned());
        let mut selected_detail_tab = if cars { self.car_detail_tab } else { self.track_detail_tab };
        ui.columns(2, |cols| {
            Self::card(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if cars { "DETALHES DO VEÍCULO" } else { "DETALHES DO CIRCUITO" }).size(9.0).strong().color(ACCENT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("PRÉ-VISUALIZAÇÃO").size(8.0).color(MUTED));
                    });
                });
                ui.add_space(4.0);
                ui.heading(RichText::new(selected_entry.map(|entry| entry.name.as_str()).unwrap_or("Nenhum item selecionado")).size(16.0));
                ui.label(RichText::new(if cars { "Detalhes lidos da pasta do veículo" } else { "Detalhes lidos da pasta do circuito" }).size(10.0).color(MUTED));
                ui.separator();
                ui.horizontal(|ui| {
                    for (i, label) in (if cars { ["Visão geral", "Skins", "Dados", "Setups"] } else { ["Visão geral", "Layouts", "Pits", "Dados"] }).iter().enumerate() {
                        let active = selected_detail_tab == i;
                        let tab = egui::Button::new(
                            RichText::new(*label)
                                .size(9.0)
                                .strong()
                                .color(if active { ACCENT } else { MUTED }),
                        )
                        .fill(if active { PANEL_ALT } else { Color32::TRANSPARENT })
                        .stroke(if active { Stroke::new(1.0, ACCENT) } else { Stroke::NONE });
                        if ui.add(tab).clicked() {
                            selected_detail_tab = i;
                        }
                    }
                });
                ui.add_space(8.0);
                match selected_detail_tab {
                    0 => {
                        info_row(ui, "Identificador", selected_entry.map(|entry| entry.id.as_str()).unwrap_or("—"));
                        if let Some(entry) = selected_entry {
                            info_row(ui, "Estado", if entry.enabled { "Ativado" } else { "Desativado" });
                            if cars {
                                info_row(ui, "Marca", if entry.brand.is_empty() { "—" } else { &entry.brand });
                                info_row(ui, "Classe", if entry.category.is_empty() { "—" } else { &entry.category });
                                info_row(ui, "Ano", if entry.year.is_empty() { "—" } else { &entry.year });
                                info_row(ui, "Skins", &entry.variants.len().to_string());
                            } else {
                                info_row(ui, "País / região", if entry.category.is_empty() { "—" } else { &entry.category });
                                info_row(ui, "Layouts", &entry.variants.len().to_string());
                            }
                            info_row(ui, "Origem", if entry.id.starts_with("ks_") { "Conteúdo Kunos (heurística)" } else { "Conteúdo local / mod" });
                        } else {
                            info_row(ui, "Estado", "Item não encontrado na instalação");
                            ui.label(RichText::new("Selecione um item existente na lista para consultar seus dados.").size(9.0).color(MUTED));
                        }
                    }
                    1 => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if cars { "SKINS DISPONÍVEIS" } else { "LAYOUTS DISPONÍVEIS" }).size(9.0).strong().color(MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(entry) = selected_entry {
                                    ui.label(RichText::new(format!("{} itens", entry.variants.len())).size(9.0).color(MUTED));
                                }
                            });
                        });
                        if let Some(entry) = selected_entry {
                            let variant_names = entry.variants.clone();
                            let parent_path = entry.path.clone();
                            if variant_names.is_empty() {
                                Self::card(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(12.0);
                                        ui.label(RichText::new(if cars { "▧" } else { "▤" }).size(25.0).color(MUTED));
                                        ui.label(RichText::new(if cars { "Nenhuma skin encontrada" } else { "Nenhum layout adicional encontrado" }).strong());
                                        ui.label(RichText::new(if cars { "As pinturas instaladas aparecerão nesta galeria." } else { "Os layouts encontrados nesta pista aparecerão aqui." }).size(9.0).color(MUTED));
                                        ui.add_space(12.0);
                                    });
                                });
                            } else {
                                ui.columns(3, |columns| {
                                    for (index, name) in variant_names.iter().enumerate() {
                                        let column_index = index % 3;
                                        let is_selected = if cars {
                                            self.selected_skin == *name
                                        } else {
                                            self.selected_layout == *name
                                        };
                                        let preview_path = if cars {
                                            Self::skin_preview_path(&parent_path, name)
                                        } else {
                                            Self::track_layout_preview_path(&parent_path, name)
                                                .or_else(|| selected_entry.and_then(|entry| entry.preview_path.clone()))
                                        };
                                        let fill = if is_selected {
                                            Color32::from_rgb(35, 48, 61)
                                        } else {
                                            PANEL
                                        };
                                        let outline = if is_selected {
                                            Stroke::new(1.3, ACCENT)
                                        } else {
                                            Stroke::new(1.0, BORDER)
                                        };
                                        egui::Frame::none()
                                            .fill(fill)
                                            .stroke(outline)
                                            .rounding(6.0)
                                            .inner_margin(egui::Margin::same(7.0))
                                            .show(&mut columns[column_index], |ui| {
                                                ui.set_width(ui.available_width());
                                                self.draw_content_preview(
                                                    ui,
                                                    preview_path.as_ref(),
                                                    if cars { "SKIN PREVIEW" } else { "LAYOUT PREVIEW" },
                                                    Vec2::new(ui.available_width(), 76.0),
                                                    if cars { Page::Cars } else { Page::Tracks },
                                                );
                                                ui.add_space(5.0);
                                                ui.label(RichText::new(name).strong().size(9.5).color(TEXT));
                                                ui.label(RichText::new(if cars { "Livery" } else { "Circuit layout" }).size(8.0).color(MUTED));
                                                ui.add_space(4.0);
                                                if ui.add_sized(
                                                    [ui.available_width(), 24.0],
                                                    egui::Button::new(if is_selected { "✓  Selecionado" } else { "Selecionar" }),
                                                ).clicked() {
                                                    if cars {
                                                        self.selected_skin = name.clone();
                                                        self.status_message = format!("Skin selecionada: {name}");
                                                    } else {
                                                        self.selected_layout = name.clone();
                                                        self.status_message = format!("Layout selecionado: {name}");
                                                    }
                                                }
                                            });
                                        columns[column_index].add_space(8.0);
                                    }
                                });
                            }
                        } else {
                            ui.label(RichText::new("Item não encontrado na instalação.").size(9.0).color(MUTED));
                        }
                    }
                    2 => {
                        ui.label(RichText::new(if cars { "DADOS TÉCNICOS" } else { "ESTRUTURA DO CIRCUITO" }).size(9.0).strong().color(MUTED));
                        ui.vertical_centered(|ui| {
                            ui.add_space(10.0);
                            ui.label(RichText::new("Dados técnicos ainda não indexados").strong().size(11.0));
                            ui.label(RichText::new(if cars {
                                "A leitura de potência, motor, tração e massa será adicionada ao scanner."
                            } else {
                                "A leitura de extensão, boxes e pit lane será adicionada ao scanner."
                            }).size(9.0).color(MUTED));
                            ui.add_space(10.0);
                        });
                    }
                    _ => {
                        ui.label(RichText::new(if cars { "SETUPS LOCAIS" } else { "INFORMAÇÕES ADICIONAIS" }).size(9.0).strong().color(MUTED));
                        if cars {
                            let setups = self.available_setups_for_car(&selected_id, &self.selected_track);
                            if setups.is_empty() {
                                ui.label(RichText::new("Nenhum setup local encontrado para este carro e pista.").size(9.0).color(MUTED));
                            } else {
                                for setup in setups.iter() {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("▤").color(ACCENT));
                                        ui.label(RichText::new(setup).size(10.0));
                                    });
                                }
                            }
                        } else {
                            ui.label(RichText::new("Informações adicionais da pista ainda não indexadas.").size(9.0).color(MUTED));
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled(false, egui::Button::new("Abrir pasta"))
                        .on_hover_text("Abertura de pastas será integrada em uma etapa posterior.");
                    ui.add_enabled(false, egui::Button::new("Propriedades"))
                        .on_hover_text("Editor de propriedades ainda não implementado.");
                });
            });
            Self::card(&mut cols[1], |ui| {
                ui.label(RichText::new(if cars { "PRÉ-VISUALIZAÇÃO DO VEÍCULO" } else { "PRÉ-VISUALIZAÇÃO DO CIRCUITO" })
                    .size(9.0).strong().color(ACCENT));
                ui.add_space(5.0);
                self.draw_content_preview(
                    ui,
                    selected_preview.as_ref(),
                    if cars { "CAR PREVIEW" } else { "TRACK PREVIEW" },
                    Vec2::new(ui.available_width(), 154.0),
                    if cars { Page::Cars } else { Page::Tracks },
                );
                ui.add_space(7.0);
                ui.heading(RichText::new(&selected_title).size(14.0).strong().color(TEXT));
                ui.label(RichText::new(&selected_category).size(9.5).color(MUTED));
                ui.label(RichText::new(&selected_state).size(8.5).strong().color(
                    if selected_entry.is_some_and(|entry| entry.enabled) { GREEN } else { MUTED }
                ));
                ui.separator();
                ui.label(RichText::new("AÇÕES RÁPIDAS").size(9.0).strong().color(ACCENT));
                ui.add_space(5.0);
                let can_use_in_drive = selected_entry.is_some_and(|entry| entry.enabled);
                if ui.add_enabled(can_use_in_drive, egui::Button::new("▶  Usar no Quick Drive"))
                    .clicked()
                {
                    self.page = Page::Drive;
                    self.drive_tab = if cars { DriveTab::Car } else { DriveTab::Track };
                }
                if !can_use_in_drive {
                    ui.label(RichText::new("Selecione um item instalado e ativado para usar no Quick Drive.").size(9.0).color(MUTED));
                }
                if ui.add_sized([ui.available_width(), 30.0], egui::Button::new(if cars { "▧  Gerenciar skins" } else { "▤  Gerenciar layouts" })).clicked() {
                    selected_detail_tab = 1;
                    self.status_message = "Painel de gerenciamento visual selecionado; integração local pendente.".into();
                }
                if ui.add_sized([ui.available_width(), 30.0], egui::Button::new("⚙  Configurações do conteúdo")).clicked() {
                    self.page = Page::Settings;
                    self.settings_page = SettingsPage::Content;
                }
                ui.add_space(9.0);
                ui.label(RichText::new("INFORMAÇÕES DA BIBLIOTECA").size(9.0).strong().color(MUTED));
                info_row(ui, "Itens detectados", &count.to_string());
                info_row(ui, "Pesquisa", if if cars { self.cars_search.is_empty() } else { self.tracks_search.is_empty() } { "Sem filtro" } else { "Texto informado" });
                ui.add_space(5.0);
                ui.label(RichText::new("Nomes, identificadores, skins e layouts são lidos das pastas locais. Pré-visualizações e especificações técnicas completas ainda não foram integradas.").size(9.0).color(MUTED));
            });
        });
        if cars { self.car_detail_tab = selected_detail_tab; } else { self.track_detail_tab = selected_detail_tab; }
        ui.add_space(10.0);
        ui.label(RichText::new("A indexação básica está ativa. Imagens de prévia, especificações técnicas completas, setups e gerenciamento de skins ainda estão pendentes.").color(MUTED).size(10.0));
    }

    fn touch_preview_path(&mut self, path: &PathBuf) {
        self.preview_clock = self.preview_clock.wrapping_add(1);
        self.preview_last_used.insert(path.clone(), self.preview_clock);
        if self.preview_last_used.len() > MAX_PREVIEW_TRACKED_PATHS {
            let oldest = self.preview_last_used.iter()
                .filter(|(candidate, _)| *candidate != path)
                .min_by_key(|(_, stamp)| *stamp)
                .map(|(candidate, _)| candidate.clone());
            if let Some(oldest) = oldest {
                self.preview_last_used.remove(&oldest);
                self.preview_textures.remove(&oldest);
                self.preview_failures.remove(&oldest);
            }
        }
    }

    fn evict_least_recent_preview(&mut self, protected: &PathBuf) {
        if self.preview_textures.len() < MAX_PREVIEW_TEXTURES {
            return;
        }
        let oldest = self.preview_textures.keys()
            .filter(|candidate| *candidate != protected)
            .min_by_key(|candidate| self.preview_last_used.get(*candidate).copied().unwrap_or(0))
            .cloned();
        if let Some(oldest) = oldest {
            self.preview_textures.remove(&oldest);
            self.preview_last_used.remove(&oldest);
            self.preview_failures.remove(&oldest);
        }
    }

    fn draw_content_preview(&mut self, ui: &mut egui::Ui, path: Option<&PathBuf>, label: &str, size: Vec2, open_page: Page) -> egui::Rect {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() { self.page = open_page; }
        ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(37, 40, 45));
        ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, BORDER));
        if let Some(path) = path {
            self.touch_preview_path(path);
            if !self.preview_textures.contains_key(path)
                && !self.preview_failures.contains(path)
                && !self.pending_previews.contains(path)
            {
                let slot = self.preview_active.fetch_update(
                    Ordering::AcqRel,
                    Ordering::Acquire,
                    |active| (active < 2).then_some(active + 1),
                );
                if slot.is_ok() {
                    self.pending_previews.insert(path.clone());
                    let image_path = path.clone();
                    let sender = self.preview_tx.clone();
                    let repaint_ctx = ui.ctx().clone();
                    let active_workers = Arc::clone(&self.preview_active);
                    std::thread::spawn(move || {
                        let decoded = image::ImageReader::open(&image_path)
                            .ok()
                            .and_then(|reader| reader.decode().ok())
                            .map(|image| {
                                let image = image.thumbnail(640, 360).to_rgba8();
                                let dimensions = [image.width() as usize, image.height() as usize];
                                egui::ColorImage::from_rgba_unmultiplied(dimensions, image.as_raw())
                            });
                        let _ = sender.send((image_path, decoded));
                        active_workers.fetch_sub(1, Ordering::AcqRel);
                        repaint_ctx.request_repaint();
                    });
                }
            }
            if let Some(texture) = self.preview_textures.get(path) {
                let image_size = texture.size_vec2();
                let image_aspect = image_size.x / image_size.y.max(1.0);
                let target_aspect = rect.width() / rect.height().max(1.0);
                let uv = if image_aspect > target_aspect {
                    let visible = target_aspect / image_aspect;
                    egui::Rect::from_min_max(egui::pos2((1.0 - visible) * 0.5, 0.0), egui::pos2((1.0 + visible) * 0.5, 1.0))
                } else {
                    let visible = image_aspect / target_aspect;
                    egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - visible) * 0.5), egui::pos2(1.0, (1.0 + visible) * 0.5))
                };
                ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
            } else {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(10.0), MUTED);
            }
        } else {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(10.0), MUTED);
        }
        rect
    }

    fn skin_preview_path(car_path: &std::path::Path, skin: &str) -> Option<PathBuf> {
        if skin.is_empty() { return None; }
        [
            car_path.join("skins").join(skin).join("preview.jpg"),
            car_path.join("skins").join(skin).join("preview.png"),
            car_path.join("skins").join(skin).join("livery.png"),
            car_path.join("skins").join(skin).join("ui_skin.jpg"),
        ].into_iter().find(|candidate| candidate.is_file())
    }

    fn track_layout_preview_path(track_path: &std::path::Path, layout: &str) -> Option<PathBuf> {
        if layout.is_empty() { return None; }
        let layout_path = track_path.join(layout);
        [
            layout_path.join("ui").join("preview.png"),
            layout_path.join("ui").join("preview.jpg"),
            layout_path.join("preview.png"),
            layout_path.join("preview.jpg"),
        ].into_iter().find(|candidate| candidate.is_file())
    }

    fn wind_direction_dial(ui: &mut egui::Ui, direction: &mut f32) {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(72.0), egui::Sense::click_and_drag());
        let center = rect.center();
        let radius = 28.0;
        if (response.dragged() || response.clicked()) {
            if let Some(pointer) = response.interact_pointer_pos() {
                *direction = (pointer.x - center.x).atan2(center.y - pointer.y).to_degrees().rem_euclid(360.0);
            }
        }
        let painter = ui.painter();
        painter.circle_filled(center, radius + 3.0, Color32::from_rgb(29, 32, 37));
        painter.circle_stroke(center, radius + 3.0, Stroke::new(1.0, BORDER));
        for (angle, label) in [(0.0_f32, "N"), (90.0, "E"), (180.0, "S"), (270.0, "W")] {
            let radians = angle.to_radians();
            let point = center + Vec2::new(radians.sin(), -radians.cos()) * (radius - 2.0);
            painter.text(point, egui::Align2::CENTER_CENTER, label, FontId::proportional(7.0), MUTED);
        }
        let radians = direction.to_radians();
        let tip = center + Vec2::new(radians.sin(), -radians.cos()) * (radius - 9.0);
        painter.line_segment([center, tip], Stroke::new(2.5, ACCENT));
        painter.circle_filled(center, 3.5, TEXT);
        ui.label(RichText::new(format!("{:.0}°", *direction)).size(10.0).color(TEXT));
    }

    fn snapshot_drive_preset(&self, name: String) -> QuickDrivePreset {
        QuickDrivePreset {
            name,
            selected_car: self.selected_car.clone(),
            selected_skin: self.selected_skin.clone(),
            selected_track: self.selected_track.clone(),
            selected_layout: self.selected_layout.clone(),
            session: self.session, setup: self.drive_setup.clone(),
            driver_name: self.drive_driver_name.clone(),
            driver_nationality: self.drive_driver_nationality.clone(),
            laps: self.drive_laps, session_duration: self.drive_session_duration,
            weekend_practice_duration: self.drive_weekend_practice_duration,
            weekend_qualifying_duration: self.drive_weekend_qualifying_duration,
            ai_level: self.drive_ai_level, ai_level_min: self.drive_ai_level_min,
            aggression_min: self.drive_aggression_min, jump_start_penalty: self.drive_jump_start_penalty.clone(),
            manual_grid: self.drive_manual_grid, random_starting_position: self.drive_random_position,
            opponents_grid: self.drive_opponents_grid.clone(),
            ghost_car: self.drive_ghost_car,
            do_not_record_ghost: self.drive_do_not_record_ghost, ghost_advantage: self.drive_ghost_advantage,
            time: self.drive_time, random_time: self.drive_random_time,
            time_multiplier: self.drive_time_multiplier, temperature: self.drive_temperature,
            random_temperature: self.drive_random_temperature,
            custom_road_temperature: self.drive_custom_road_temperature,
            road_temperature: Some(self.drive_road_temperature),
            wind_speed: self.drive_wind_speed,
            wind_speed_min: Some(if self.drive_random_wind_speed { self.drive_wind_speed_min } else { self.drive_wind_speed }),
            wind_speed_max: Some(if self.drive_random_wind_speed { self.drive_wind_speed_max } else { self.drive_wind_speed }),
            random_wind_speed: self.drive_random_wind_speed,
            wind_direction: self.drive_wind_direction,
            ballast: self.drive_ballast, restrictor: self.drive_restrictor, opponents: self.drive_opponents,
            position: self.drive_position, aggression: self.drive_aggression, density: self.drive_density,
            weather: self.drive_weather.clone(), random_weather: self.drive_random_weather,
            track_state: self.drive_track_state.clone(),
            track_session_start: Some(self.drive_track_session_start),
            track_session_transfer: Some(self.drive_track_session_transfer),
            track_randomness: Some(self.drive_track_randomness),
            track_lap_gain: Some(self.drive_track_lap_gain),
            start_from: self.drive_start_from.clone(), penalties: self.drive_penalties,
            abs: self.drive_abs_mode != 0, traction_control: self.drive_tc_mode != 0,
            abs_mode: Some(self.drive_abs_mode), traction_control_mode: Some(self.drive_tc_mode),
            auto_clutch: self.auto_clutch,
            fuel: self.fuel, tyre_wear: self.tyre_wear, damage: self.damage,
            damage_multiplier: Some(self.drive_damage_multiplier),
            tyre_blankets: self.drive_tyre_blankets, specific_controls: self.drive_specific_controls,
            custom_data: self.drive_use_custom_data, extended_physics: self.drive_extended_physics,
            controls_preset: self.drive_controls_preset.clone(),
            ideal_line: self.drive_ideal_line,
            auto_blip: self.drive_auto_blip,
            stability_control: self.drive_stability_control,
            auto_brake: self.drive_auto_brake,
            auto_shifter: self.drive_auto_shifter,
            slipstream: self.drive_slipstream,
        }
    }

    fn apply_drive_preset(&mut self, preset: &QuickDrivePreset) {
        self.selected_car = preset.selected_car.clone();
        self.selected_skin = preset.selected_skin.clone();
        self.selected_track = preset.selected_track.clone();
        self.selected_layout = preset.selected_layout.clone();
        self.drive_driver_name = preset.driver_name.clone();
        self.drive_driver_nationality = preset.driver_nationality.clone();
        self.drive_setup = preset.setup.clone();
        self.session = preset.session.min(8);
        self.drive_laps = preset.laps.clamp(1, 100);
        self.drive_session_duration = preset.session_duration.clamp(1.0, 180.0);
        self.drive_weekend_practice_duration = preset.weekend_practice_duration.clamp(1.0, 180.0);
        self.drive_weekend_qualifying_duration = preset.weekend_qualifying_duration.clamp(1.0, 180.0);
        self.drive_ai_level = preset.ai_level.clamp(0.0, 100.0);
        self.drive_ai_level_min = preset.ai_level_min.clamp(0.0, self.drive_ai_level);
        self.drive_jump_start_penalty = preset.jump_start_penalty.clone();
        self.drive_manual_grid = preset.manual_grid;
        self.drive_random_position = preset.random_starting_position;
        self.drive_opponents_grid = preset.opponents_grid.iter().take(29).cloned().map(|mut opponent| {
            if !self.cars_cache.iter().any(|car| car.id == opponent.car_id && car.enabled) {
                opponent.car_id = self.selected_car.clone();
                opponent.skin_id.clear();
                opponent.setup_id.clear();
                opponent.random_skin = true;
            }
            opponent.ai_level = opponent.ai_level.clamp(0.0, 100.0);
            opponent.aggression = opponent.aggression.clamp(0.0, 100.0);
            opponent.ballast = opponent.ballast.clamp(0.0, 200.0);
            opponent.restrictor = opponent.restrictor.clamp(0.0, 100.0);
            opponent.driver_name = opponent.driver_name.chars().take(48).collect();
            opponent
        }).collect();
        self.drive_ghost_car = preset.ghost_car;
        self.drive_do_not_record_ghost = preset.do_not_record_ghost;
        self.drive_ghost_advantage = preset.ghost_advantage.clamp(0.0, 5.0);
        self.drive_time = preset.time.clamp(0.0, 23.99);
        self.drive_random_time = preset.random_time;
        self.drive_time_multiplier = preset.time_multiplier.clamp(0.1, 60.0);
        self.drive_temperature = preset.temperature.clamp(0.0, 40.0);
        self.drive_random_temperature = preset.random_temperature;
        self.drive_road_temperature = preset.road_temperature.unwrap_or((preset.temperature * 1.2 + 5.0).clamp(0.0, 60.0)).clamp(0.0, 60.0);
        self.drive_custom_road_temperature = preset.custom_road_temperature;
        self.drive_wind_speed = preset.wind_speed.clamp(0.0, 35.0);
        self.drive_wind_speed_min = preset.wind_speed_min.unwrap_or(preset.wind_speed).clamp(0.0, 35.0);
        self.drive_wind_speed_max = preset.wind_speed_max.unwrap_or(preset.wind_speed).clamp(self.drive_wind_speed_min, 35.0);
        self.drive_random_wind_speed = preset.random_wind_speed;
        self.drive_wind_direction = preset.wind_direction.rem_euclid(360.0);
        self.drive_ballast = preset.ballast.clamp(0.0, 200.0);
        self.drive_restrictor = preset.restrictor.clamp(0.0, 100.0);
        self.drive_opponents = if self.drive_manual_grid {
            self.drive_opponents_grid.len().min(29) as f32
        } else {
            preset.opponents.clamp(if matches!(self.session, 0 | 1) { 0.0 } else { 1.0 }, 29.0)
        };
        self.drive_position = preset.position.clamp(1.0, 30.0);
        self.drive_aggression = preset.aggression.clamp(0.0, 100.0);
        self.drive_aggression_min = preset.aggression_min.clamp(0.0, self.drive_aggression);
        self.drive_density = preset.density.clamp(0.0, 100.0);
        self.drive_weather = if weather_option_available(&self.weather_options, &preset.weather) {
            preset.weather.clone()
        } else {
            self.weather_options.first().cloned().unwrap_or_else(|| "3_clear".into())
        };
        self.drive_random_weather = preset.random_weather;
        self.drive_track_state = preset.track_state.clone();
        let (_, start_default, transfer_default, randomness_default, lap_gain_default) =
            quick_drive::track_properties(&preset.track_state);
        self.drive_track_session_start = preset.track_session_start.unwrap_or(start_default as f32).clamp(0.0, 100.0);
        self.drive_track_session_transfer = preset.track_session_transfer.unwrap_or(transfer_default as f32).clamp(0.0, 100.0);
        self.drive_track_randomness = preset.track_randomness.unwrap_or(randomness_default as f32).clamp(0.0, 10.0);
        self.drive_track_lap_gain = preset.track_lap_gain.unwrap_or(lap_gain_default as f32).clamp(0.0, 1000.0);
        self.drive_start_from = preset.start_from.clone();
        self.drive_penalties = preset.penalties;
        self.drive_abs_mode = preset.abs_mode.unwrap_or(if preset.abs { 1 } else { 0 }).min(2);
        self.drive_tc_mode = preset.traction_control_mode.unwrap_or(if preset.traction_control { 1 } else { 0 }).min(2);
        self.auto_clutch = preset.auto_clutch;
        self.fuel = preset.fuel;
        self.tyre_wear = preset.tyre_wear;
        self.damage = preset.damage;
        self.drive_damage_multiplier = preset.damage_multiplier.unwrap_or(if preset.damage { 100.0 } else { 0.0 }).clamp(0.0, 1000.0);
        self.drive_tyre_blankets = preset.tyre_blankets;
        self.drive_specific_controls = preset.specific_controls;
        self.drive_use_custom_data = preset.custom_data;
        self.drive_extended_physics = preset.extended_physics;
        self.drive_controls_preset = preset.controls_preset.clone();
        self.drive_ideal_line = preset.ideal_line;
        self.drive_auto_blip = preset.auto_blip;
        self.drive_stability_control = preset.stability_control.clamp(0.0, 100.0);
        self.drive_auto_brake = preset.auto_brake;
        self.drive_auto_shifter = preset.auto_shifter;
        self.drive_slipstream = preset.slipstream;
    }

    fn build_quick_drive_config(&self) -> Result<SessionConfig, String> {
        let car = self.cars_cache.iter().find(|entry| entry.id == self.selected_car && entry.enabled)
            .ok_or_else(|| "O carro selecionado não existe ou está desativado.".to_owned())?;
        let track = self.tracks_cache.iter().find(|entry| entry.id == self.selected_track && entry.enabled)
            .ok_or_else(|| "A pista selecionada não existe ou está desativada.".to_owned())?;
        let skin = if car.variants.iter().any(|value| value == &self.selected_skin) {
            self.selected_skin.clone()
        } else {
            car.variants.first().cloned().unwrap_or_else(|| "default".into())
        };
        let layout = if track.variants.iter().any(|value| value == &self.selected_layout) {
            self.selected_layout.clone()
        } else {
            String::new()
        };

        let mut setup_car_ids = self.drive_opponents_grid.iter().map(|opponent| opponent.car_id.clone()).collect::<HashSet<_>>();
        setup_car_ids.insert(car.id.clone());
        let setup_options_by_car = setup_car_ids.into_iter()
            .map(|car_id| { let setups = self.available_setups_for_car(&car_id, &track.id); (car_id, setups) })
            .collect::<HashMap<_, _>>();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos() as usize).unwrap_or(0);
        let mut opponents = Vec::new();
        if matches!(self.session, 0 | 1 | 2 | 4 | 8) {
            if self.drive_manual_grid {
                for (index, saved) in self.drive_opponents_grid.iter().take(29).enumerate() {
                    let selected = self.cars_cache.iter()
                        .find(|entry| entry.id == saved.car_id && entry.enabled)
                        .ok_or_else(|| format!("O adversário {} usa um carro ausente ou desativado. Selecione outro carro no grid.", index + 1))?;
                    let selected_skin = if saved.random_skin || !selected.variants.iter().any(|value| value == &saved.skin_id) {
                        selected.variants.get((index + seed) % selected.variants.len().max(1)).cloned().unwrap_or_else(|| "default".into())
                    } else {
                        saved.skin_id.clone()
                    };
                    let setup = setup_options_by_car.get(&selected.id)
                        .filter(|setups| setups.iter().any(|value| value == &saved.setup_id))
                        .map(|_| saved.setup_id.clone()).unwrap_or_default();
                    opponents.push(RaceOpponent {
                        car_id: selected.id.clone(),
                        skin_id: selected_skin,
                        setup,
                        driver_name: if saved.driver_name.trim().is_empty() { format!("AI Driver {}", index + 1) } else { saved.driver_name.clone() },
                        nationality: saved.nationality.clone(),
                        ai_level: saved.ai_level,
                        aggression: saved.aggression,
                        ballast: saved.ballast,
                        restrictor: saved.restrictor,
                    });
                }
            } else {
                let count = if self.session == 4 {
                    (self.drive_density.clamp(0.0, 100.0) * 0.29).round() as usize
                } else {
                    self.drive_opponents.round().clamp(if matches!(self.session, 0 | 1) { 0.0 } else { 1.0 }, 29.0) as usize
                };
                let candidates = self.cars_cache.iter().filter(|entry| entry.enabled && entry.id != car.id).collect::<Vec<_>>();
                let candidate_order = shuffled_indices(candidates.len(), seed);
                for index in 0..count {
                    let selected = if candidates.is_empty() { car } else { candidates[candidate_order[index % candidate_order.len()]] };
                    let selected_skin = selected.variants.get((index + seed) % selected.variants.len().max(1))
                        .cloned().unwrap_or_else(|| "default".into());
                    let variation = ((index.wrapping_mul(37).wrapping_add(seed)) % 101) as f32 / 100.0;
                    opponents.push(RaceOpponent {
                        car_id: selected.id.clone(),
                        skin_id: selected_skin,
                        setup: String::new(),
                        driver_name: format!("{} {}", selected.name, index + 1),
                        nationality: String::new(),
                        ai_level: self.drive_ai_level_min + (self.drive_ai_level - self.drive_ai_level_min) * variation,
                        aggression: self.drive_aggression_min + (self.drive_aggression - self.drive_aggression_min) * variation,
                        ballast: 0.0,
                        restrictor: 0.0,
                    });
                }
            }
        }

        if matches!(self.session, 2 | 8) && opponents.is_empty() {
            return Err("Adicione pelo menos um adversário ao grid da corrida.".into());
        }

        if self.session == 6 {
            opponents.push(RaceOpponent {
                car_id: car.id.clone(),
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

        Ok(SessionConfig {
            session: self.session,
            car_id: car.id.clone(),
            skin_id: skin,
            player_driver_name: self.drive_driver_name.clone(),
            player_nationality: self.drive_driver_nationality.clone(),
            player_setup: self.drive_setup.clone(),
            track_id: track.id.clone(),
            track_layout: layout,
            laps: self.drive_laps,
            duration_minutes: self.drive_session_duration,
            weekend_practice_minutes: self.drive_weekend_practice_duration,
            weekend_qualifying_minutes: self.drive_weekend_qualifying_duration,
            ai_level: self.drive_ai_level,
            penalties: self.drive_penalties,
            jump_start_penalty: self.drive_jump_start_penalty.clone(),
            starting_position: self.drive_position.round().max(1.0) as u32,
            random_starting_position: self.drive_random_position,
            start_from: self.drive_start_from.clone(),
            player_ballast: self.drive_ballast,
            player_restrictor: self.drive_restrictor,
            time_hours: if self.drive_random_time { (seed % 2400) as f32 / 100.0 } else { self.drive_time },
            time_multiplier: self.drive_time_multiplier,
            ambient_temperature: if self.drive_random_temperature { (seed % 4001) as f32 / 100.0 } else { self.drive_temperature },
            road_temperature: self.drive_road_temperature,
            custom_road_temperature: self.drive_custom_road_temperature,
            wind_speed_min: if self.drive_random_wind_speed { self.drive_wind_speed_min } else { self.drive_wind_speed },
            wind_speed_max: if self.drive_random_wind_speed { self.drive_wind_speed_max } else { self.drive_wind_speed },
            wind_direction: self.drive_wind_direction,
            weather: if self.drive_random_weather && !self.weather_options.is_empty() {
                self.weather_options[seed % self.weather_options.len()].clone()
            } else { self.drive_weather.clone() },
            track_state: self.drive_track_state.clone(),
            track_session_start: self.drive_track_session_start,
            track_session_transfer: self.drive_track_session_transfer,
            track_randomness: self.drive_track_randomness,
            track_lap_gain: self.drive_track_lap_gain,
            ghost_car: self.drive_ghost_car,
            record_ghost: self.drive_ghost_car && !self.drive_do_not_record_ghost,
            ghost_advantage: self.drive_ghost_advantage,
            abs: self.drive_abs_mode,
            traction_control: self.drive_tc_mode,
            auto_clutch: self.auto_clutch,
            fuel: self.fuel,
            tyre_wear: self.tyre_wear,
            damage: self.damage,
            damage_multiplier: self.drive_damage_multiplier,
            tyre_blankets: self.drive_tyre_blankets,
            use_unpacked_data: self.drive_use_custom_data,
            controls_preset: if self.drive_specific_controls { self.drive_controls_preset.clone() } else { String::new() },
            extended_physics: self.drive_extended_physics,
            ideal_line: self.drive_ideal_line,
            auto_blip: self.drive_auto_blip,
            stability_control: self.drive_stability_control,
            auto_brake: self.drive_auto_brake,
            auto_shifter: self.drive_auto_shifter,
            slipstream: self.drive_slipstream,
            opponents,
        })
    }

    fn start_quick_drive(&mut self) {
        if self.running_game.is_some() {
            self.status_message = "O Assetto Corsa já está em execução.".into();
            return;
        }
        let Some(installation) = self.installation.as_ref() else {
            self.status_message = "Instalação do Assetto Corsa não detectada.".into();
            return;
        };
        let executable = installation.executable.clone();
        let root = installation.root.clone();
        let config = match self.build_quick_drive_config() {
            Ok(config) => config,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        let car_data_restore = match quick_drive::prepare_unpacked_data(&root, &config) {
            Ok(restore) => restore,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        let (race_ini, restore) = match quick_drive::write_race_ini(&config) {
            Ok(result) => result,
            Err(error) => {
                let data_restore_error = car_data_restore.and_then(|restore| restore.restore().err());
                self.status_message = data_restore_error
                    .map(|restore_error| format!("{error}. Falha ao restaurar dados do carro: {restore_error}"))
                    .unwrap_or(error);
                return;
            }
        };
        match Command::new(&executable).current_dir(&root).spawn() {
            Ok(child) => {
                self.running_game = Some(child);
                self.race_ini_restore = Some(restore);
                self.car_data_restore = car_data_restore;
                self.status_message = format!("Assetto Corsa iniciado. Configuração: {}", race_ini.display());
            }
            Err(error) => {
                let race_restore_error = restore.restore().err();
                let data_restore_error = car_data_restore.and_then(|restore| restore.restore().err());
                self.status_message = [race_restore_error, data_restore_error].into_iter()
                    .flatten().fold(format!("Falha ao iniciar o jogo: {error}"), |message, restore_error| {
                        format!("{message}. {restore_error}")
                    });
            }
        }
    }

    fn available_setups_for_car(&self, car_id: &str, track_id: &str) -> Vec<String> {
        let profile = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from);
        let Some(profile) = profile else { return Vec::new(); };
        let safe_car = crate::core::quick_drive::safe_content_id(car_id);
        let safe_track = crate::core::quick_drive::safe_content_id(track_id);
        if safe_car.is_empty() || safe_track.is_empty() { return Vec::new(); }
        let car_directory = profile.join("Documents").join("Assetto Corsa").join("setups").join(safe_car);
        let directories = [car_directory.join(safe_track), car_directory];
        let mut setups = Vec::new();
        for directory in directories {
            for entry in std::fs::read_dir(directory).ok().into_iter().flatten().filter_map(Result::ok) {
                if !entry.file_type().map(|kind| kind.is_file()).unwrap_or(false) { continue; }
                let path = entry.path();
                if !path.extension().and_then(|extension| extension.to_str())
                    .map(|extension| extension.eq_ignore_ascii_case("ini")).unwrap_or(false) {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                    if !setups.iter().any(|value: &String| value.eq_ignore_ascii_case(stem)) {
                        setups.push(stem.to_owned());
                    }
                }
            }
        }
        setups.sort_by_key(|name| name.to_ascii_lowercase());
        setups
    }

    fn drive_page(&mut self, ui: &mut egui::Ui) {
        let car_options = Arc::clone(&self.cars_cache);
        let selected_track_for_setups = self.selected_track.clone();
        let track_options = Arc::clone(&self.tracks_cache);
        let weather_options = Arc::clone(&self.weather_options);
        let selected_car_id = self.selected_car.clone();
        let selected_track_id = self.selected_track.clone();
        let selected_car_entry = car_options.iter().find(|entry| entry.id == selected_car_id);
        let selected_track_entry = track_options.iter().find(|entry| entry.id == selected_track_id);
        let car_name = selected_car_entry.map(|entry| entry.name.clone()).unwrap_or_else(|| selected_car_id.clone());
        let track_name = selected_track_entry.map(|entry| entry.name.clone()).unwrap_or_else(|| selected_track_id.clone());
        let car_skins = selected_car_entry.map(|entry| entry.variants.clone()).unwrap_or_default();
        let selected_setup_car = self.selected_car.clone();
        let setup_options = self.cached_setups_for_car(&selected_setup_car, &selected_track_for_setups);
        if !self.drive_setup.is_empty() && !setup_options.contains(&self.drive_setup) {
            self.drive_setup.clear();
        }
        let track_layouts = selected_track_entry.map(|entry| entry.variants.clone()).unwrap_or_default();
        if !car_skins.contains(&self.selected_skin) {
            self.selected_skin = if car_skins.iter().any(|skin| skin.eq_ignore_ascii_case("default")) {
                car_skins.iter().find(|skin| skin.eq_ignore_ascii_case("default")).cloned().unwrap_or_default()
            } else { car_skins.first().cloned().unwrap_or_default() };
        }
        if !track_layouts.contains(&self.selected_layout) {
            self.selected_layout = track_layouts.first().cloned().unwrap_or_default();
        }
        let car_preview_key = format!("car:{selected_car_id}:{}", self.selected_skin);
        let car_preview = if let Some(cached) = self.preview_path_cache.get(&car_preview_key) {
            cached.clone()
        } else {
            let resolved = selected_car_entry.and_then(|entry| {
                Self::skin_preview_path(&entry.path, &self.selected_skin).or_else(|| entry.preview_path.clone())
            });
            self.preview_path_cache.insert(car_preview_key, resolved.clone());
            resolved
        };
        let track_preview_key = format!("track:{selected_track_id}:{}", self.selected_layout);
        let track_preview = if let Some(cached) = self.preview_path_cache.get(&track_preview_key) {
            cached.clone()
        } else {
            let resolved = selected_track_entry.and_then(|entry| {
                Self::track_layout_preview_path(&entry.path, &self.selected_layout).or_else(|| entry.preview_path.clone())
            });
            self.preview_path_cache.insert(track_preview_key, resolved.clone());
            resolved
        };

        // CM Quick Drive is organized as a compact selector/conditions strip,
        // a narrow information-and-assists column, a session-mode frame and a bottom action row.
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(160.0, 166.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(160.0);
                let rect = self.draw_content_preview(ui, car_preview.as_ref(), "CAR PREVIEW", Vec2::new(160.0, 120.0), Page::Cars);
                ui.painter().rect_filled(egui::Rect::from_min_max(rect.left_bottom() - Vec2::new(0.0, 23.0), rect.right_bottom()), 0.0, Color32::from_black_alpha(185));
                ui.painter().text(rect.left_bottom() + Vec2::new(7.0, -7.0), egui::Align2::LEFT_BOTTOM, &car_name, FontId::proportional(10.0), TEXT);
                ui.add_space(5.0);
                egui::ComboBox::from_id_source("qd_car")
                    .width(154.0)
                    .selected_text(&car_name)
                    .show_ui(ui, |ui| {
                        for entry in car_options.iter() {
                            if entry.enabled {
                                ui.selectable_value(&mut self.selected_car, entry.id.clone(), &entry.name);
                            }
                        }
                    });
                egui::ComboBox::from_id_source("qd_car_skin")
                    .width(154.0)
                    .selected_text(if self.selected_skin.is_empty() { "Skin" } else { &self.selected_skin })
                    .show_ui(ui, |ui| {
                        for skin in &car_skins {
                            ui.selectable_value(&mut self.selected_skin, skin.clone(), skin);
                        }
                    });
            });
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(Vec2::new(160.0, 166.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(160.0);
                let rect = self.draw_content_preview(ui, track_preview.as_ref(), "TRACK PREVIEW", Vec2::new(160.0, 120.0), Page::Tracks);
                ui.painter().rect_filled(egui::Rect::from_min_max(rect.left_bottom() - Vec2::new(0.0, 23.0), rect.right_bottom()), 0.0, Color32::from_black_alpha(185));
                ui.painter().text(rect.left_bottom() + Vec2::new(7.0, -7.0), egui::Align2::LEFT_BOTTOM, &track_name, FontId::proportional(10.0), TEXT);
                ui.add_space(5.0);
                egui::ComboBox::from_id_source("qd_track")
                    .width(154.0)
                    .selected_text(&track_name)
                    .show_ui(ui, |ui| {
                        for entry in track_options.iter() {
                            if entry.enabled {
                                ui.selectable_value(&mut self.selected_track, entry.id.clone(), &entry.name);
                            }
                        }
                    });
                egui::ComboBox::from_id_source("qd_track_layout")
                    .width(154.0)
                    .selected_text(if self.selected_layout.is_empty() { "Layout" } else { &self.selected_layout })
                    .show_ui(ui, |ui| {
                        for layout in &track_layouts {
                            ui.selectable_value(&mut self.selected_layout, layout.clone(), layout);
                        }
                    });
            });
            ui.add_space(18.0);
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 166.0), Layout::top_down(Align::Min), |ui| {
                ui.columns(3, |columns| {
                    columns[0].vertical(|ui| {
                        ui.label(RichText::new("TIME").size(9.0).strong().color(MUTED));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if self.drive_random_time { "RANDOM".to_owned() } else { format!("{:02.0}:00", self.drive_time.floor()) }).size(17.0).strong().color(TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.menu_button("⋯", |ui| {
                                    ui.label("TIME MULTIPLIER");
                                    ui.add(egui::Slider::new(&mut self.drive_time_multiplier, 0.1..=60.0).show_value(true).suffix("×"));
                                });
                                if ui.small_button("↻").on_hover_text("Restaurar horário padrão").clicked() {
                                    self.drive_time = 14.0;
                                    self.drive_random_time = false;
                                    self.drive_time_multiplier = 1.0;
                                }
                            });
                        });
                        ui.add_enabled_ui(!self.drive_random_time, |ui| {
                            ui.add(egui::Slider::new(&mut self.drive_time, 0.0..=23.99).show_value(false));
                        });
                        ui.checkbox(&mut self.drive_random_time, "Random time");
                        ui.add_space(7.0);
                        ui.label(RichText::new("TRACK STATE").size(9.0).strong().color(MUTED));
                        ui.horizontal(|ui| {
                            let previous = self.drive_track_state.clone();
                            egui::ComboBox::from_id_source("qd_track_state")
                                .selected_text(&self.drive_track_state)
                                .width((ui.available_width() - 28.0).max(90.0))
                                .show_ui(ui, |ui| {
                                    for value in ["Green", "Fast", "Optimum", "Dusty", "Old", "Slow"] {
                                        ui.selectable_value(&mut self.drive_track_state, value.to_owned(), value);
                                    }
                                });
                            if previous != self.drive_track_state {
                                let (_, start, transfer, randomness, lap_gain) = quick_drive::track_properties(&self.drive_track_state);
                                self.drive_track_session_start = start as f32;
                                self.drive_track_session_transfer = transfer as f32;
                                self.drive_track_randomness = randomness as f32;
                                self.drive_track_lap_gain = lap_gain as f32;
                            }
                            ui.menu_button("⋯", |ui| {
                                ui.label("SESSION START GRIP");
                                ui.add(egui::Slider::new(&mut self.drive_track_session_start, 0.0..=100.0).show_value(true).suffix("%"));
                                ui.label("SESSION TRANSFER");
                                ui.add(egui::Slider::new(&mut self.drive_track_session_transfer, 0.0..=100.0).show_value(true).suffix("%"));
                                ui.label("RANDOMNESS");
                                ui.add(egui::Slider::new(&mut self.drive_track_randomness, 0.0..=10.0).show_value(true));
                                ui.label("LAP GAIN");
                                ui.add(egui::Slider::new(&mut self.drive_track_lap_gain, 0.0..=1000.0).show_value(true));
                            });
                        });
                    });
                    columns[1].vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("WEATHER").size(9.0).strong().color(MUTED));
                            if ui.small_button("Ideal").on_hover_text("Apply clear weather, optimum grip, mild temperature and no wind").clicked() {
                                self.drive_random_weather = false;
                                self.drive_weather = if weather_option_available(&self.weather_options, "3_clear") {
                                    "3_clear".into()
                                } else {
                                    self.weather_options.first().cloned().unwrap_or_else(|| "3_clear".into())
                                };
                                self.drive_random_temperature = false;
                                self.drive_temperature = 22.0;
                                self.drive_custom_road_temperature = false;
                                self.drive_road_temperature = 31.0;
                                self.drive_random_wind_speed = false;
                                self.drive_wind_speed = 0.0;
                                self.drive_wind_speed_min = 0.0;
                                self.drive_wind_speed_max = 0.0;
                                self.drive_wind_direction = 0.0;
                                self.drive_random_time = false;
                                self.drive_time = 14.0;
                                self.drive_time_multiplier = 1.0;
                                self.drive_track_state = "Optimum".into();
                                let (_, start, transfer, randomness, lap_gain) = quick_drive::track_properties("Optimum");
                                self.drive_track_session_start = start as f32;
                                self.drive_track_session_transfer = transfer as f32;
                                self.drive_track_randomness = randomness as f32;
                                self.drive_track_lap_gain = lap_gain as f32;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(!self.drive_random_weather, |ui| {
                                egui::ComboBox::from_id_source("qd_weather")
                                    .selected_text(if self.drive_random_weather { "Random weather" } else { weather_label(&self.drive_weather) })
                                    .width((ui.available_width() - 58.0).max(90.0))
                                    .show_ui(ui, |ui| {
                                        for value in weather_options.iter() {
                                            ui.selectable_value(&mut self.drive_weather, value.clone(), weather_label(value));
                                        }
                                    });
                            });
                            ui.checkbox(&mut self.drive_random_weather, "Random");
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("WIND SPEED").size(9.0).strong().color(MUTED));
                            ui.menu_button("⋯", |ui| {
                                ui.checkbox(&mut self.drive_random_wind_speed, "Random wind speed");
                            });
                        });
                        if self.drive_random_wind_speed {
                            ui.add(egui::Slider::new(&mut self.drive_wind_speed_min, 0.0..=self.drive_wind_speed_max).show_value(true).text("Min").suffix(" km/h"));
                            ui.add(egui::Slider::new(&mut self.drive_wind_speed_max, self.drive_wind_speed_min..=35.0).show_value(true).text("Max").suffix(" km/h"));
                        } else {
                            ui.add(egui::Slider::new(&mut self.drive_wind_speed, 0.0..=35.0).show_value(true).suffix(" km/h"));
                        }
                    });
                    columns[2].vertical(|ui| {
                        ui.label(RichText::new("TEMPERATURE").size(9.0).strong().color(MUTED));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if self.drive_random_temperature { "RANDOM".to_owned() } else { format!("{:.0} °C", self.drive_temperature) }).size(17.0).strong().color(TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.menu_button("⋯", |ui| {
                                    ui.checkbox(&mut self.drive_random_temperature, "Random temperature");
                                    ui.checkbox(&mut self.drive_custom_road_temperature, "Custom road temperature");
                                    if self.drive_custom_road_temperature {
                                        ui.label("ROAD TEMPERATURE");
                                        ui.add(egui::Slider::new(&mut self.drive_road_temperature, 0.0..=60.0).show_value(true).suffix(" °C"));
                                    }
                                });
                                if ui.small_button("↻").on_hover_text("Restaurar temperatura padrão").clicked() {
                                    self.drive_temperature = 22.0;
                                    self.drive_random_temperature = false;
                                    self.drive_road_temperature = 31.0;
                                    self.drive_custom_road_temperature = false;
                                }
                            });
                        });
                        ui.add_enabled_ui(!self.drive_random_temperature, |ui| {
                            ui.add(egui::Slider::new(&mut self.drive_temperature, 0.0..=40.0).show_value(false));
                        });
                        ui.add_space(7.0);
                        ui.label(RichText::new("WIND DIRECTION").size(9.0).strong().color(MUTED));
                        Self::wind_direction_dial(ui, &mut self.drive_wind_direction);
                    });
                });
            });
        });

        ui.add_space(9.0);
        ui.separator();
        ui.add_space(9.0);

        let remaining = ui.available_width();
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(180.0, ui.available_height().min(380.0)), Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical().max_height(ui.available_height()).show(ui, |ui| {
                    ui.set_width(180.0);
                ui.label(RichText::new("CAR SETTINGS").size(9.0).strong().color(MUTED));
                ui.label(RichText::new("CAR SETUP").size(8.0).color(MUTED));
                egui::ComboBox::from_id_source("qd_player_setup")
                    .selected_text(if self.drive_setup.is_empty() { "Default" } else { &self.drive_setup })
                    .width(164.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.drive_setup, String::new(), "Default");
                        for setup in setup_options.iter() {
                            ui.selectable_value(&mut self.drive_setup, setup.clone(), setup);
                        }
                    });
                ui.checkbox(&mut self.drive_tyre_blankets, "Tyre blankets");
                egui::CollapsingHeader::new(
                    RichText::new("DRIVER INFORMATION").size(8.5).strong().color(MUTED),
                )
                .id_source("qd_driver_information")
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(RichText::new("DRIVER NAME").size(8.0).color(MUTED));
                    ui.add(egui::TextEdit::singleline(&mut self.drive_driver_name).desired_width(164.0));
                    ui.label(RichText::new("NATIONALITY").size(8.0).color(MUTED));
                    ui.add(egui::TextEdit::singleline(&mut self.drive_driver_nationality).desired_width(164.0));
                });
                ui.add_space(5.0);
                ui.checkbox(&mut self.drive_specific_controls, "Car-specific controls");
                ui.add_enabled_ui(self.drive_specific_controls, |ui| {
                    egui::ComboBox::from_id_source("qd_controls_preset")
                        .selected_text(if self.drive_controls_preset.is_empty() {
                            "Current controls".to_owned()
                        } else {
                            controls_preset_label(&self.drive_controls_preset)
                        })
                        .width(164.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.drive_controls_preset, String::new(), "Current controls");
                            for preset in &self.controls_preset_options {
                                ui.selectable_value(&mut self.drive_controls_preset, preset.clone(), controls_preset_label(preset));
                            }
                        });
                    if self.controls_preset_options.is_empty() {
                        ui.label(RichText::new("No presets in cfg/controllers").size(9.0).color(MUTED));
                    }
                });
                egui::CollapsingHeader::new(
                    RichText::new("EMULATOR / CSP OPTIONS").size(8.5).strong().color(MUTED),
                )
                .id_source("qd_emulator_options")
                .default_open(false)
                .show(ui, |ui| {
                    ui.checkbox(&mut self.drive_use_custom_data, "Use unpacked data if available");
                    ui.checkbox(&mut self.drive_extended_physics, "Use extended physics")
                        .on_hover_text("Requires active CSP and unpacked data for the selected car. The car.ini change is backed up and restored after the game closes.");
                });
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                egui::CollapsingHeader::new(
                    RichText::new("ASSISTS & REALISM").size(9.0).strong().color(MUTED),
                )
                .id_source("qd_assists_and_realism")
                .default_open(false)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.menu_button("⋯", |ui| {
                                if ui.button("Restore default assists").clicked() {
                                    self.drive_abs_mode = 0;
                                    self.drive_tc_mode = 0;
                                    self.auto_clutch = false;
                                    self.drive_ideal_line = false;
                                    self.drive_auto_blip = false;
                                    self.drive_stability_control = 0.0;
                                    self.drive_auto_brake = false;
                                    self.drive_auto_shifter = false;
                                    self.drive_slipstream = true;
                                    self.fuel = true;
                                    self.tyre_wear = true;
                                    self.damage = true;
                                    self.drive_damage_multiplier = 100.0;
                                    self.drive_tyre_blankets = false;
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label("ABS");
                        egui::ComboBox::from_id_source("qd_abs_mode")
                            .selected_text(match self.drive_abs_mode { 0 => "Off", 1 => "Factory", _ => "On" })
                            .width(92.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.drive_abs_mode, 0, "Off");
                                ui.selectable_value(&mut self.drive_abs_mode, 1, "Factory");
                                ui.selectable_value(&mut self.drive_abs_mode, 2, "On");
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label("TC");
                        egui::ComboBox::from_id_source("qd_tc_mode")
                            .selected_text(match self.drive_tc_mode { 0 => "Off", 1 => "Factory", _ => "On" })
                            .width(92.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.drive_tc_mode, 0, "Off");
                                ui.selectable_value(&mut self.drive_tc_mode, 1, "Factory");
                                ui.selectable_value(&mut self.drive_tc_mode, 2, "On");
                            });
                    });
                    ui.checkbox(&mut self.auto_clutch, "Automatic clutch");
                    ui.checkbox(&mut self.drive_ideal_line, "Ideal line");
                    ui.checkbox(&mut self.drive_auto_blip, "Auto blip");
                    ui.checkbox(&mut self.drive_auto_brake, "Auto brake");
                    ui.checkbox(&mut self.drive_auto_shifter, "Auto shifter");
                    ui.checkbox(&mut self.drive_slipstream, "Slipstream");
                    ui.label(RichText::new("STABILITY CONTROL").size(8.0).color(MUTED));
                    ui.add(egui::Slider::new(&mut self.drive_stability_control, 0.0..=100.0).step_by(1.0).show_value(true).suffix("%"));
                    ui.checkbox(&mut self.tyre_wear, "Tyre wear");
                    ui.checkbox(&mut self.fuel, "Fuel consumption");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.damage, "Mechanical damage");
                        ui.menu_button("⋯", |ui| {
                            ui.label("DAMAGE MULTIPLIER");
                            ui.add(egui::Slider::new(&mut self.drive_damage_multiplier, 0.0..=1000.0).show_value(true).suffix("%"));
                        });
                    });
                });
                });
            });
            ui.add_space(18.0);
            ui.allocate_ui_with_layout(Vec2::new((remaining - 198.0).max(320.0), ui.available_height().min(380.0)), Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    for (index, label) in [
                        (0, "PRACTICE"),
                        (3, "HOTLAP"),
                        (7, "TIME ATTACK"),
                        (2, "RACE"),
                        (4, "TRACK DAY"),
                        (8, "WEEKEND"),
                        (5, "DRIFT"),
                        (6, "DRAG"),
                    ] {
                        let selected = self.session == index;
                        let response = ui.selectable_label(
                            selected,
                            RichText::new(label)
                                .size(10.0)
                                .strong()
                                .color(if selected { ACCENT } else { MUTED }),
                        );
                        if response.clicked() {
                            self.session = index;
                        }
                    }
                    egui::ComboBox::from_id_source("qd_more_modes")
                        .selected_text("MORE")
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(self.session == 1, "Qualifying").clicked() {
                                self.session = 1;
                            }
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("⚙", |ui| {
                            ui.checkbox(&mut self.show_advanced, "Show advanced options");
                            ui.checkbox(&mut self.drive_manual_grid, "Customize opponent grid");
                        });
                        ui.menu_button("?", |ui| {
                            ui.label("Quick Drive builds a local Assetto Corsa session.");
                            ui.separator();
                            ui.label("Choose a car, track and session mode, then configure weather, assists and opponents.");
                            ui.label("Use GO to start the game. Previous race, assists and controls files, plus temporary car data changes, are restored when the game closes.");
                        });
                    });
                });
                ui.add_space(7.0);
                ui.separator();
                ui.add_space(12.0);
                let session_name = ["Practice", "Qualifying", "Race", "Hotlap", "Track Day", "Drift", "Drag", "Time Attack", "Race Weekend"][self.session.min(8)];
                ui.label(RichText::new(session_name).size(17.0).strong().color(TEXT));
                ui.label(RichText::new("SESSION SETTINGS").size(9.0).strong().color(MUTED));
                ui.add_space(12.0);
                ui.columns(2, |columns| {
                    columns[0].vertical(|ui| {
                        match self.session {
                            0 | 1 => {
                                ui.label(RichText::new("SESSION DURATION").size(9.0).strong().color(MUTED));
                                ui.add(egui::Slider::new(&mut self.drive_session_duration, 1.0..=180.0).show_value(true).suffix(" min"));
                                if self.drive_manual_grid {
                                    ui.label(RichText::new(format!("MANUAL GRID · {} OPPONENTS", self.drive_opponents_grid.len())).size(9.0).color(MUTED));
                                } else {
                                    ui.label(RichText::new("OPPONENTS").size(9.0).strong().color(MUTED));
                                    ui.add(egui::Slider::new(&mut self.drive_opponents, 0.0..=29.0).show_value(true));
                                }
                                ui.label(RichText::new("AI STRENGTH RANGE").size(9.0).strong().color(MUTED));
                                let ai_max = self.drive_ai_level;
                                ui.add(egui::Slider::new(&mut self.drive_ai_level_min, 0.0..=ai_max).show_value(true).text("Min"));
                                let ai_min = self.drive_ai_level_min;
                                ui.add(egui::Slider::new(&mut self.drive_ai_level, ai_min..=100.0).show_value(true).text("Max"));
                                ui.checkbox(&mut self.drive_penalties, "Penalties");
                                ui.add_space(10.0);
                                ui.label(RichText::new("START FROM").size(9.0).strong().color(MUTED));
                                egui::ComboBox::from_id_source("qd_start_from").selected_text(&self.drive_start_from).width(ui.available_width()).show_ui(ui, |ui| {
                                    for value in ["Pits", "Starting grid"] {
                                        ui.selectable_value(&mut self.drive_start_from, value.to_owned(), value);
                                    }
                                });
                            }
                            2 | 8 => {
                                if self.drive_manual_grid {
                                    ui.label(RichText::new(format!("MANUAL GRID · {} OPPONENTS", self.drive_opponents_grid.len())).size(9.0).strong().color(MUTED));
                                    ui.label(RichText::new("Opponent count is controlled by the roster below.").size(9.0).color(MUTED));
                                } else {
                                    ui.label(RichText::new("OPPONENTS").size(9.0).strong().color(MUTED));
                                    ui.add(egui::Slider::new(&mut self.drive_opponents, 1.0..=29.0).show_value(true));
                                }
                                ui.label(RichText::new("STARTING POSITION").size(9.0).strong().color(MUTED));
                                ui.checkbox(&mut self.drive_random_position, "Random position");
                                let grid_limit = if self.drive_manual_grid {
                                    (self.drive_opponents_grid.len() + 1).max(1) as f32
                                } else { 30.0 };
                                self.drive_position = self.drive_position.clamp(1.0, grid_limit);
                                ui.add_enabled_ui(!self.drive_random_position, |ui| {
                                    ui.add(egui::Slider::new(&mut self.drive_position, 1.0..=grid_limit).show_value(true));
                                });
                                if self.session == 8 {
                                    ui.label(RichText::new("PRACTICE DURATION").size(9.0).strong().color(MUTED));
                                    ui.add(egui::Slider::new(&mut self.drive_weekend_practice_duration, 1.0..=180.0).show_value(true).suffix(" min"));
                                    ui.label(RichText::new("QUALIFYING DURATION").size(9.0).strong().color(MUTED));
                                    ui.add(egui::Slider::new(&mut self.drive_weekend_qualifying_duration, 1.0..=180.0).show_value(true).suffix(" min"));
                                }
                                ui.label(RichText::new("RACE LAPS").size(9.0).strong().color(MUTED));
                                ui.add(egui::Slider::new(&mut self.drive_laps, 1..=100).show_value(true).suffix(" laps"));
                                ui.label(RichText::new("AI STRENGTH RANGE").size(9.0).strong().color(MUTED));
                                let ai_max = self.drive_ai_level;
                                ui.add(egui::Slider::new(&mut self.drive_ai_level_min, 0.0..=ai_max).show_value(true).text("Min"));
                                let ai_min = self.drive_ai_level_min;
                                ui.add(egui::Slider::new(&mut self.drive_ai_level, ai_min..=100.0).show_value(true).text("Max"));
                                ui.checkbox(&mut self.drive_penalties, "Penalties");
                                ui.label(RichText::new("JUMP START PENALTY").size(9.0).strong().color(MUTED));
                                egui::ComboBox::from_id_source("qd_jump_start_penalty")
                                    .selected_text(&self.drive_jump_start_penalty)
                                    .width(ui.available_width())
                                    .show_ui(ui, |ui| {
                                        for value in ["Disabled", "Pits", "Drive-through"] {
                                            ui.selectable_value(&mut self.drive_jump_start_penalty, value.to_owned(), value);
                                        }
                                    });
                            }
                            3 => {
                                ui.checkbox(&mut self.drive_ghost_car, "Ghost car");
                                ui.add_enabled_ui(self.drive_ghost_car, |ui| {
                                    ui.checkbox(&mut self.drive_do_not_record_ghost, "Do not record ghost car");
                                    ui.label(RichText::new("GHOST CAR ADVANTAGE").size(9.0).strong().color(MUTED));
                                    ui.add(egui::Slider::new(&mut self.drive_ghost_advantage, 0.0..=5.0).show_value(true).suffix(" s"));
                                });
                                ui.checkbox(&mut self.drive_penalties, "Penalties");
                            }
                            4 => {
                                if self.drive_manual_grid {
                                    ui.label(RichText::new(format!("MANUAL TRAFFIC GRID · {} CARS", self.drive_opponents_grid.len())).size(9.0).strong().color(MUTED));
                                    ui.label(RichText::new("Traffic density is replaced by the custom roster.").size(9.0).color(MUTED));
                                } else {
                                    ui.label(RichText::new("TRAFFIC DENSITY").size(9.0).strong().color(MUTED));
                                    ui.add(egui::Slider::new(&mut self.drive_density, 0.0..=100.0).show_value(true).suffix("%"));
                                }
                                ui.label(RichText::new("SESSION DURATION").size(9.0).strong().color(MUTED));
                                ui.add(egui::Slider::new(&mut self.drive_session_duration, 1.0..=180.0).show_value(true).suffix(" min"));
                            }
                            _ => {
                                ui.label(RichText::new("SESSION RULES").size(9.0).strong().color(MUTED));
                                ui.checkbox(&mut self.drive_penalties, "Penalties");
                            }
                        }
                    });
                    columns[1].vertical(|ui| {
                        ui.label(RichText::new("BALLAST").size(9.0).strong().color(MUTED));
                        ui.add(egui::Slider::new(&mut self.drive_ballast, 0.0..=200.0).show_value(true).suffix(" kg"));
                        ui.add_space(8.0);
                        ui.label(RichText::new("RESTRICTOR").size(9.0).strong().color(MUTED));
                        ui.add(egui::Slider::new(&mut self.drive_restrictor, 0.0..=100.0).show_value(true).suffix("%"));
                        ui.add_space(8.0);
                        if matches!(self.session, 0 | 1 | 2 | 4 | 8) {
                            ui.label(RichText::new("AI AGGRESSION RANGE").size(9.0).strong().color(MUTED));
                            let aggression_max = self.drive_aggression;
                            ui.add(egui::Slider::new(&mut self.drive_aggression_min, 0.0..=aggression_max).show_value(true).text("Min"));
                            let aggression_min = self.drive_aggression_min;
                            ui.add(egui::Slider::new(&mut self.drive_aggression, aggression_min..=100.0).show_value(true).text("Max"));
                        }
                    });
                });
            });
        });

        if matches!(self.session, 0 | 1 | 2 | 4 | 8) {
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(7.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.drive_manual_grid, "Customize opponent grid manually");
                if self.drive_manual_grid {
                    ui.label(RichText::new(format!("{} / 29", self.drive_opponents_grid.len())).size(10.0).color(MUTED));
                }
            });
            if self.drive_manual_grid {
                egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).rounding(6.0)
                    .inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("OPPONENT ROSTER").size(10.0).strong().color(TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(self.drive_opponents_grid.len() < 29, egui::Button::new("+ Add opponent")).clicked() {
                                    let car_id = car_options.iter().find(|car| car.enabled && car.id != self.selected_car)
                                        .or_else(|| car_options.iter().find(|car| car.enabled))
                                        .map(|car| car.id.clone()).unwrap_or_else(|| self.selected_car.clone());
                                    let number = self.drive_opponents_grid.len() + 1;
                                    self.drive_opponents_grid.push(QuickDriveOpponent {
                                        car_id,
                                        driver_name: format!("AI Driver {number}"),
                                        nationality: String::new(),
                                        skin_id: String::new(),
                                        setup_id: String::new(),
                                        random_skin: true,
                                        ai_level: self.drive_ai_level,
                                        aggression: self.drive_aggression,
                                        ballast: 0.0,
                                        restrictor: 0.0,
                                    });
                                    self.drive_opponents = self.drive_opponents_grid.len() as f32;
                                }
                                if ui.add_enabled(self.drive_opponents_grid.len() < 29, egui::Button::new("Auto-fill grid")).on_hover_text("Fill all remaining grid slots with installed cars").clicked() {
                                    let available = car_options.iter()
                                        .filter(|car| car.enabled && car.id != self.selected_car)
                                        .collect::<Vec<_>>();
                                    let fallback = car_options.iter().find(|car| car.enabled);
                                    let initial_count = self.drive_opponents_grid.len();
                                    let ai_level = self.drive_ai_level;
                                    let aggression = self.drive_aggression;
                                    for index in initial_count..29 {
                                        let selected = if available.is_empty() {
                                            fallback
                                        } else {
                                            Some(available[(index - initial_count) % available.len()])
                                        };
                                        let car_id = selected.map(|car| car.id.clone())
                                            .unwrap_or_else(|| self.selected_car.clone());
                                        self.drive_opponents_grid.push(QuickDriveOpponent {
                                            car_id,
                                            driver_name: format!("AI Driver {}", index + 1),
                                            nationality: String::new(),
                                            skin_id: String::new(),
                                            setup_id: String::new(),
                                            random_skin: true,
                                            ai_level,
                                            aggression,
                                            ballast: 0.0,
                                            restrictor: 0.0,
                                        });
                                    }
                                    self.drive_opponents = self.drive_opponents_grid.len() as f32;
                                }
                                if ui.add_enabled(!self.drive_opponents_grid.is_empty(), egui::Button::new("Clear roster"))
                                    .on_hover_text("Remove every opponent from the custom grid").clicked() {
                                    self.drive_opponents_grid.clear();
                                    self.drive_opponents = 0.0;
                                }
                            });
                        });
                        if self.drive_opponents_grid.is_empty() {
                            ui.label(RichText::new("No opponents added. Use “Add opponent” to build the grid.").size(10.0).color(MUTED));
                        }
                        let opponent_count = self.drive_opponents_grid.len();
                        let mut remove_opponent = None;
                        let mut duplicate_opponent = None;
                        let mut reorder_opponent = None;
                        for (index, opponent) in self.drive_opponents_grid.iter_mut().enumerate() {
                            ui.add_space(5.0);
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:02}", index + 1)).size(10.0).strong().color(ACCENT));
                                    let current_car_name = car_options.iter().find(|car| car.id == opponent.car_id)
                                        .map(|car| car.name.clone()).unwrap_or_else(|| opponent.car_id.clone());
                                    egui::ComboBox::from_id_source(("qd_opponent_car", index))
                                        .width(175.0)
                                        .selected_text(if current_car_name.is_empty() { "Select car" } else { &current_car_name })
                                        .show_ui(ui, |ui| {
                                            for car in car_options.iter() {
                                                if car.enabled && ui.selectable_value(&mut opponent.car_id, car.id.clone(), &car.name).changed() {
                                                    opponent.skin_id.clear();
                                                    opponent.setup_id.clear();
                                                    opponent.random_skin = true;
                                                }
                                            }
                                        });
                                    let current_skins = car_options.iter().find(|car| car.id == opponent.car_id)
                                        .map(|car| car.variants.clone()).unwrap_or_default();
                                    egui::ComboBox::from_id_source(("qd_opponent_skin", index))
                                        .width(125.0)
                                        .selected_text(if opponent.random_skin { "Random skin" } else { current_skins.iter().find(|skin| **skin == opponent.skin_id).map(String::as_str).unwrap_or("Select skin") })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut opponent.random_skin, true, "Random skin");
                                            for skin in &current_skins {
                                                if ui.selectable_label(!opponent.random_skin && opponent.skin_id == *skin, skin).clicked() {
                                                    opponent.skin_id = skin.clone();
                                                    opponent.random_skin = false;
                                                }
                                            }
                                        });
                                    ui.add_sized([125.0, 22.0], egui::TextEdit::singleline(&mut opponent.driver_name).hint_text("Driver name"));
                                    ui.add_sized([75.0, 22.0], egui::TextEdit::singleline(&mut opponent.nationality).hint_text("Country"));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("✕").on_hover_text("Remove opponent").clicked() {
                                            remove_opponent = Some(index);
                                        }
                                        if ui.add_enabled(opponent_count < 29, egui::Button::new("⧉"))
                                            .on_hover_text("Duplicate opponent with the same car and settings").clicked() {
                                            duplicate_opponent = Some(index);
                                        }
                                        if index + 1 < opponent_count
                                            && ui.small_button("↓").on_hover_text("Move down").clicked() {
                                            reorder_opponent = Some((index, index + 1));
                                        }
                                        if index > 0 && ui.small_button("↑").on_hover_text("Move up").clicked() {
                                            reorder_opponent = Some((index, index - 1));
                                        }
                                    });
                                });
                                ui.columns(5, |columns| {
                                    columns[0].label(RichText::new("AI STRENGTH").size(8.0).color(MUTED));
                                    columns[0].add(egui::Slider::new(&mut opponent.ai_level, 0.0..=100.0).show_value(true));
                                    columns[1].label(RichText::new("AGGRESSION").size(8.0).color(MUTED));
                                    columns[1].add(egui::Slider::new(&mut opponent.aggression, 0.0..=100.0).show_value(true));
                                    columns[2].label(RichText::new("BALLAST").size(8.0).color(MUTED));
                                    columns[2].add(egui::Slider::new(&mut opponent.ballast, 0.0..=200.0).show_value(true).suffix(" kg"));
                                    columns[3].label(RichText::new("RESTRICTOR").size(8.0).color(MUTED));
                                    columns[3].add(egui::Slider::new(&mut opponent.restrictor, 0.0..=100.0).show_value(true).suffix("%"));
                                    columns[4].label(RichText::new("SETUP").size(8.0).color(MUTED));
                                    let setup_key = format!("{}/{}", opponent.car_id, self.selected_track);
                                    let setups = self.setup_cache.get(&setup_key).cloned().unwrap_or_else(|| Arc::new(Vec::new()));
                                    egui::ComboBox::from_id_source(("qd_opponent_setup", index))
                                        .selected_text(if opponent.setup_id.is_empty() { "Default" } else { &opponent.setup_id })
                                        .width(columns[4].available_width())
                                        .show_ui(&mut columns[4], |ui| {
                                            ui.selectable_value(&mut opponent.setup_id, String::new(), "Default");
                                            for setup in setups.iter() {
                                                ui.selectable_value(&mut opponent.setup_id, setup.clone(), setup);
                                            }
                                        });
                                });
                            });
                        }
                        if let Some(index) = remove_opponent {
                            self.drive_opponents_grid.remove(index);
                            self.drive_opponents = self.drive_opponents_grid.len() as f32;
                        } else if let Some(index) = duplicate_opponent {
                            if self.drive_opponents_grid.len() < 29 && index < self.drive_opponents_grid.len() {
                                let mut copy = self.drive_opponents_grid[index].clone();
                                let base_name = if copy.driver_name.trim().is_empty() {
                                    format!("AI Driver {}", index + 1)
                                } else {
                                    copy.driver_name.trim().to_owned()
                                };
                                copy.driver_name = format!("{base_name} Copy").chars().take(48).collect();
                                self.drive_opponents_grid.insert(index + 1, copy);
                                self.drive_opponents = self.drive_opponents_grid.len() as f32;
                            }
                        } else if let Some((from, to)) = reorder_opponent {
                            if from < self.drive_opponents_grid.len() && to < self.drive_opponents_grid.len() {
                                let opponent = self.drive_opponents_grid.remove(from);
                                self.drive_opponents_grid.insert(to, opponent);
                            }
                        }
                    });
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let preset_names = self.drive_presets.iter().enumerate().map(|(index, preset)| (index, preset.name.clone())).collect::<Vec<_>>();
            let selected_name = self.selected_drive_preset.and_then(|index| self.drive_presets.get(index)).map(|preset| preset.name.clone()).unwrap_or_else(|| "Unsaved".into());
            let mut selected = self.selected_drive_preset;
            egui::ComboBox::from_id_source("qd_presets")
                .width(210.0)
                .selected_text(&selected_name)
                .show_ui(ui, |ui| {
                    for (index, name) in &preset_names {
                        ui.selectable_value(&mut selected, Some(*index), name);
                    }
                });
            if selected != self.selected_drive_preset {
                self.selected_drive_preset = selected;
                if let Some(preset) = selected.and_then(|index| self.drive_presets.get(index)).cloned() {
                    self.drive_preset_name = preset.name.clone();
                    self.apply_drive_preset(&preset);
                } else {
                    self.drive_preset_name.clear();
                }
            }
            ui.add_sized([150.0, 26.0], egui::TextEdit::singleline(&mut self.drive_preset_name).hint_text("Preset name"));
            if ui.button("Save preset").on_hover_text("Salvar a configuração atual como um novo preset").clicked() {
                let index = self.drive_presets.len();
                let entered_name = self.drive_preset_name.trim().to_owned();
                let name = if entered_name.is_empty() { format!("Preset {}", index + 1) } else { entered_name };
                let preset = self.snapshot_drive_preset(name.clone());
                self.drive_presets.push(preset);
                self.selected_drive_preset = Some(index);
                self.drive_preset_name = name.clone();
                self.status_message = format!("Preset \"{}\" salvo.", name);
            }
            let data_restore_available = self.installation.as_ref()
                .map(|installation| quick_drive::unpacked_data_restore_available(&installation.root))
                .unwrap_or(false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(self.running_game.is_none(), egui::Button::new(RichText::new("▶  GO").strong()).fill(GREEN).min_size(Vec2::new(104.0, 31.0))).clicked() {
                    self.start_quick_drive();
                }
                ui.menu_button("⋯", |ui| {
                    if ui.add_enabled(
                        self.selected_drive_preset.is_some() && !self.drive_preset_name.trim().is_empty(),
                        egui::Button::new("Rename preset"),
                    ).clicked() {
                        if let Some(index) = self.selected_drive_preset {
                            if let Some(preset) = self.drive_presets.get_mut(index) {
                                preset.name = self.drive_preset_name.trim().to_owned();
                                self.status_message = format!("Preset renomeado para \"{}\".", preset.name);
                            }
                        }
                        ui.close_menu();
                    }
                    if ui.add_enabled(self.selected_drive_preset.is_some(), egui::Button::new("Delete preset")).clicked() {
                        if let Some(index) = self.selected_drive_preset {
                            if index < self.drive_presets.len() {
                                let removed = self.drive_presets.remove(index);
                                self.status_message = format!("Preset \"{}\" removido.", removed.name);
                            }
                        }
                        self.selected_drive_preset = None;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.add_enabled(
                        self.running_game.is_none() && quick_drive::previous_race_ini_available(),
                        egui::Button::new("Restore configs"),
                    ).on_hover_text("Restaurar race.ini, assists.ini e controls.ini originais após fechar o jogo").clicked() {
                        self.status_message = match quick_drive::restore_previous_race_ini() {
                            Ok(()) => "Configuração anterior do Assetto Corsa restaurada.".into(),
                            Err(error) => error,
                        };
                        ui.close_menu();
                    }
                    if ui.add_enabled(
                        self.running_game.is_none() && data_restore_available,
                        egui::Button::new("Restore car data"),
                    ).on_hover_text("Recuperar data.acd e car.ini após fechar o Assetto Corsa se o launcher tiver sido encerrado antes da restauração automática").clicked() {
                        self.status_message = match self.installation.as_ref()
                            .map(|installation| quick_drive::restore_unpacked_data_for_root(&installation.root)) {
                            Some(Ok(count)) => format!("Dados originais restaurados para {} carro(s).", count),
                            Some(Err(error)) => error,
                            None => "Instalação do Assetto Corsa não detectada.".into(),
                        };
                        ui.close_menu();
                    }
                });
            });
        });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        self.header(ui, "Configurações", "Preferências do launcher, do Assetto Corsa e dos módulos instalados");
        Self::card(ui, |ui| {
                let title=match self.settings_page{SettingsPage::General=>"Geral",SettingsPage::Assetto=>"Assetto Corsa",SettingsPage::Controls=>"Controles",SettingsPage::Video=>"Vídeo",SettingsPage::Audio=>"Áudio",SettingsPage::Csp=>"Custom Shaders Patch",SettingsPage::Content=>"Conteúdo",SettingsPage::Developer=>"Desenvolvedor"};
                ui.horizontal(|ui|{ui.heading(RichText::new(title).size(17.0));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.label(RichText::new("PERFIL PADRÃO").size(9.0).color(MUTED));});});
                ui.separator();
                match self.settings_page {
                    SettingsPage::General=>{
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.label(RichText::new("APARÊNCIA").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").size(10.0).color(ACCENT));
                                    ui.label(RichText::new("Tema escuro ativo").strong().size(11.0));
                                });
                                info_row(ui, "Navegação", "Barra superior");
                                ui.add_space(8.0);
                                ui.add(egui::Slider::new(&mut self.ui_scale, 0.8..=1.4).text("Escala da interface"));
                                ui.label(RichText::new("A escala é aplicada imediatamente e mantida nas próximas sessões.").size(9.5).color(MUTED));
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.label(RichText::new("COMPORTAMENTO").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                ui.checkbox(&mut self.show_advanced, "Exibir opções avançadas");
                                ui.separator();
                                info_row(ui, "Modo de armazenamento", "Preferências locais");
                                info_row(ui, "Perfil ativo", "Padrão");
                                info_row(ui, "Estado da sincronização", "Não configurada");
                                ui.add_space(8.0);
                                ui.label(RichText::new("Vídeo e áudio já podem ser aplicados aos arquivos do jogo com backup do original. As opções sem integração real continuam identificadas como preferências locais.").size(9.5).color(MUTED));
                            });
                        });
                    },
                    SettingsPage::Assetto=>{
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.label(RichText::new("INSTALAÇÃO DETECTADA").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                info_row(ui, "Estado", if self.installation.is_some() { "Encontrada" } else { "Não encontrada" });
                                if let Some(ac) = &self.installation {
                                    let game_root = ac.root.display().to_string();
                                    let game_executable = ac.executable.display().to_string();
                                    info_row(ui, "Pasta do jogo", &game_root);
                                    info_row(ui, "Executável", &game_executable);
                                    info_row(ui, "Carros", &ac.car_count.to_string());
                                    info_row(ui, "Pistas", &ac.track_count.to_string());
                                } else {
                                    ui.label(RichText::new("O launcher procura acs.exe na instalação local.").size(10.0).color(MUTED));
                                }
                                ui.add_space(8.0);
                                if ui.add_sized([ui.available_width(), 29.0], egui::Button::new("↻  Verificar instalação novamente")).clicked() {
                                    self.refresh_detection();
                                }
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.label(RichText::new("CAMINHOS DE CONFIGURAÇÃO").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                info_row(ui, "Configurações do jogo", "Documents / Assetto Corsa / cfg");
                                info_row(ui, "Configurações CSP", "Documents / Assetto Corsa / cfg / extension");
                                info_row(ui, "Setups", "Documents / Assetto Corsa / setups");
                                ui.add_space(10.0);
                                ui.label(RichText::new("Os caminhos finais são resolvidos pelo ambiente Windows/Wine em tempo de execução.").size(9.5).color(MUTED));
                            });
                        });
                    },
                    SettingsPage::Controls=>{
                        let control_presets = self.controls_preset_options.clone();
                        let selected_control = self.drive_controls_preset.clone();
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.label(RichText::new("PERFIL DE CONTROLE").size(9.0).strong().color(ACCENT));
                                ui.add_space(6.0);
                                ui.heading(RichText::new(if selected_control.is_empty() {
                                    "Controles atuais do jogo".to_owned()
                                } else {
                                    controls_preset_label(&selected_control)
                                }).size(15.0));
                                ui.label(RichText::new("Preset selecionado para sessões do Quick Drive.").size(10.0).color(MUTED));
                                ui.add_space(10.0);
                                egui::ComboBox::from_id_source("settings_controls_preset")
                                    .width(ui.available_width())
                                    .selected_text(if self.drive_controls_preset.is_empty() {
                                        "Usar configuração atual".to_owned()
                                    } else {
                                        controls_preset_label(&self.drive_controls_preset)
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.drive_controls_preset, String::new(), "Usar configuração atual");
                                        for preset in &control_presets {
                                            ui.selectable_value(
                                                &mut self.drive_controls_preset,
                                                preset.clone(),
                                                controls_preset_label(preset),
                                            );
                                        }
                                    });
                                ui.add_space(8.0);
                                info_row(ui, "Presets encontrados", &control_presets.len().to_string());
                                info_row(ui, "Configuração específica", if self.drive_specific_controls { "Ativada no Quick Drive" } else { "Desativada no Quick Drive" });
                                if control_presets.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new("Nenhum preset de controle foi encontrado em Documents / Assetto Corsa / cfg / controllers.").size(9.5).color(MUTED));
                                }
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.label(RichText::new("MAPEAMENTO DE COMANDOS").size(9.0).strong().color(ACCENT));
                                ui.add_space(6.0);
                                for (name, description) in [
                                    ("Direção", "Eixo, zona morta e linearidade"),
                                    ("Acelerador", "Eixo e sensibilidade"),
                                    ("Freio", "Eixo, saturação e gamma"),
                                    ("Embreagem", "Eixo e ponto de atuação"),
                                    ("Câmbio", "Teclas e comandos sequenciais"),
                                ] {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(name).strong().size(10.5));
                                            ui.label(RichText::new(description).size(9.0).color(MUTED));
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new("CONFIGURADO NO JOGO").size(8.0).strong().color(MUTED));
                                        });
                                    });
                                    ui.separator();
                                }
                                ui.add_space(6.0);
                                ui.label(RichText::new("A leitura e edição dos eixos ainda não está conectada. Esta tela não altera o arquivo de controles do Assetto Corsa.").size(9.5).color(MUTED));
                            });
                        });
                        ui.add_space(10.0);
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("QUICK DRIVE").size(9.0).strong().color(ACCENT));
                                    ui.label(RichText::new("A configuração selecionada pode ser usada com controles específicos por sessão.").size(10.0).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Abrir Quick Drive").clicked() {
                                        self.page = Page::Drive;
                                    }
                                });
                            });
                        });
                    }
                    SettingsPage::Video=>{
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.label(RichText::new("TELA").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                ui.checkbox(&mut self.fullscreen, "Tela cheia");
                                ui.checkbox(&mut self.vsync, "Sincronização vertical");
                                egui::ComboBox::from_id_source("video_resolution")
                                    .width(ui.available_width())
                                    .selected_text(&self.video_resolution)
                                    .show_ui(ui, |ui| {
                                        for value in ["1280 × 720", "1366 × 768", "1600 × 900", "1920 × 1080", "2560 × 1440"] {
                                            ui.selectable_value(&mut self.video_resolution, value.to_owned(), value);
                                        }
                                    });
                                ui.label(RichText::new("Resolução preferida para a futura gravação em video.ini.").size(9.0).color(MUTED));
                                ui.add_space(7.0);
                                if ui.button("Restaurar tela padrão").clicked() {
                                    self.fullscreen = false;
                                    self.vsync = true;
                                    self.video_resolution = "1600 × 900".into();
                                }
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.label(RichText::new("QUALIDADE GRÁFICA").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                egui::ComboBox::from_id_source("video_antialiasing")
                                    .width(ui.available_width())
                                    .selected_text(format!("Antialiasing · {}", self.video_antialiasing))
                                    .show_ui(ui, |ui| {
                                        for value in ["Desativado", "2x", "4x", "8x"] {
                                            ui.selectable_value(&mut self.video_antialiasing, value.to_owned(), value);
                                        }
                                    });
                                egui::ComboBox::from_id_source("video_anisotropic")
                                    .width(ui.available_width())
                                    .selected_text(format!("Filtro anisotrópico · {}", self.video_anisotropic))
                                    .show_ui(ui, |ui| {
                                        for value in ["Desativado", "4x", "8x", "16x"] {
                                            ui.selectable_value(&mut self.video_anisotropic, value.to_owned(), value);
                                        }
                                    });
                                egui::ComboBox::from_id_source("video_reflections")
                                    .width(ui.available_width())
                                    .selected_text(format!("Reflexos · {}", self.video_reflections))
                                    .show_ui(ui, |ui| {
                                        for value in ["256 × 256", "512 × 512", "1024 × 1024", "2048 × 2048"] {
                                            ui.selectable_value(&mut self.video_reflections, value.to_owned(), value);
                                        }
                                    });
                                egui::ComboBox::from_id_source("video_shadows")
                                    .width(ui.available_width())
                                    .selected_text(format!("Sombras · {}", self.video_shadows))
                                    .show_ui(ui, |ui| {
                                        for value in ["Baixo", "Médio", "Alto", "Ultra"] {
                                            ui.selectable_value(&mut self.video_shadows, value.to_owned(), value);
                                        }
                                    });
                                ui.add_space(5.0);
                                ui.label(RichText::new("As preferências são salvas no GC Launcher. Use “Aplicar vídeo” para gravar as opções compatíveis em video.ini; o arquivo original é preservado em backup.").size(9.5).color(MUTED));
                                ui.add_space(7.0);
                                if ui.button("Restaurar qualidade padrão").clicked() {
                                    self.video_antialiasing = "4x".into();
                                    self.video_anisotropic = "8x".into();
                                    self.video_reflections = "512 × 512".into();
                                    self.video_shadows = "Médio".into();
                                }
                            });
                        });
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("APLICAR AO ASSETTO CORSA").size(9.0).strong().color(ACCENT));
                                    ui.label(RichText::new("Grava video.ini com backup do original, preservando as demais opções.").size(9.5).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Aplicar vídeo").clicked() {
                                        self.apply_video_settings();
                                    }
                                    let has_backup = crate::core::game_config::user_profile_directory()
                                        .map(|profile| crate::core::game_config::has_backup(&profile, "video.ini"))
                                        .unwrap_or(false);
                                    if ui.add_enabled(has_backup, egui::Button::new("Restaurar original")).clicked() {
                                        self.restore_game_config("video.ini");
                                    }
                                });
                            });
                        });
                    },
                    SettingsPage::Audio=>{
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.label(RichText::new("MIXAGEM").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                ui.label(RichText::new(format!("Volume geral · {:.0}%", self.audio_master_volume)).size(10.0).color(MUTED));
                                ui.add(egui::Slider::new(&mut self.audio_master_volume, 0.0..=100.0).show_value(false));
                                ui.label(RichText::new(format!("Motor · {:.0}%", self.audio_engine_volume)).size(10.0).color(MUTED));
                                ui.add(egui::Slider::new(&mut self.audio_engine_volume, 0.0..=100.0).show_value(false));
                                ui.label(RichText::new(format!("Pneus · {:.0}%", self.audio_tyre_volume)).size(10.0).color(MUTED));
                                ui.add(egui::Slider::new(&mut self.audio_tyre_volume, 0.0..=100.0).show_value(false));
                                ui.label(RichText::new(format!("Ambiente · {:.0}%", self.audio_environment_volume)).size(10.0).color(MUTED));
                                ui.add(egui::Slider::new(&mut self.audio_environment_volume, 0.0..=100.0).show_value(false));
                                ui.label(RichText::new(format!("Interface · {:.0}%", self.audio_interface_volume)).size(10.0).color(MUTED));
                                ui.add(egui::Slider::new(&mut self.audio_interface_volume, 0.0..=100.0).show_value(false));
                                ui.add_space(7.0);
                                if ui.button("Restaurar níveis padrão").clicked() {
                                    self.audio_master_volume = 80.0;
                                    self.audio_engine_volume = 85.0;
                                    self.audio_tyre_volume = 75.0;
                                    self.audio_environment_volume = 70.0;
                                    self.audio_interface_volume = 65.0;
                                }
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.label(RichText::new("DISPOSITIVO DE SAÍDA").size(9.0).strong().color(ACCENT));
                                ui.add_space(5.0);
                                ui.label(RichText::new("Saída de áudio").strong().size(11.0));
                                info_row(ui, "Dispositivo", "Controlado pelo Android / Wine");
                                info_row(ui, "Arquivo", "Documents / Assetto Corsa / cfg / audio.ini");
                                info_row(ui, "Backup", if crate::core::game_config::user_profile_directory()
                                    .map(|profile| crate::core::game_config::has_backup(&profile, "audio.ini"))
                                    .unwrap_or(false) { "Disponível" } else { "Ainda não criado" });
                                ui.add_space(8.0);
                                ui.label(RichText::new("Os níveis abaixo são gravados em [LEVELS]. A escolha do dispositivo físico permanece sob controle do host.").size(9.5).color(MUTED));
                                ui.add_space(7.0);
                                if ui.button("Restaurar saída padrão").clicked() {
                                    self.audio_output = "Padrão do sistema".into();
                                }
                            });
                        });
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("APLICAR AO ASSETTO CORSA").size(9.0).strong().color(ACCENT));
                                    ui.label(RichText::new("Grava audio.ini com backup do original.").size(9.5).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Aplicar áudio").clicked() {
                                        self.apply_audio_settings();
                                    }
                                    let has_backup = crate::core::game_config::user_profile_directory()
                                        .map(|profile| crate::core::game_config::has_backup(&profile, "audio.ini"))
                                        .unwrap_or(false);
                                    if ui.add_enabled(has_backup, egui::Button::new("Restaurar original")).clicked() {
                                        self.restore_game_config("audio.ini");
                                    }
                                });
                            });
                        });
                    },
                    SettingsPage::Csp => {
                        let detected = self.installation.as_ref().is_some_and(|a| a.has_csp);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("CUSTOM SHADERS PATCH").size(10.0).strong().color(ACCENT));
                                ui.heading(RichText::new("Configuração do CSP").size(18.0));
                                ui.label(RichText::new("Módulos, efeitos e parâmetros da extensão gráfica").size(10.0).color(MUTED));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(if detected { "● INSTALADO" } else { "○ NÃO DETECTADO" }).size(10.0).strong().color(if detected { GREEN } else { MUTED }));
                            });
                        });
                        ui.separator();
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.label(RichText::new("CATEGORIAS").size(9.0).strong().color(MUTED));
                                for (i, (name, desc)) in [
                                    ("General Patch Settings", "Opções gerais e compatibilidade"),
                                    ("Graphics Adjustments", "Iluminação, sombras e reflexos"),
                                    ("Weather FX", "Clima dinâmico e transições"),
                                    ("Rain FX", "Chuva, água e spray"),
                                    ("Track Adjustments", "Pista, materiais e superfícies"),
                                    ("Car Instruments", "Painéis e instrumentos"),
                                    ("New AI Behavior", "Comportamento de inteligência artificial"),
                                    ("GUI", "Interface e elementos visuais"),
                                    ("Extra FX", "Efeitos gráficos adicionais"),
                                    ("Smart Shadows", "Sombras dinâmicas e suavização"),
                                    ("Lighting FX", "Iluminação ambiente e fontes de luz"),
                                    ("Particles FX", "Partículas, fumaça e detritos"),
                                    ("Tyres FX", "Pneus, marcas e efeitos de contato"),
                                    ("General Patch", "Compatibilidade e recursos experimentais"),
                                ].iter().enumerate() {
                                    let selected = self.csp_category == i;
                                    if ui.selectable_label(selected, RichText::new(*name).strong().size(11.0)).clicked() {
                                        self.csp_category = i;
                                    }
                                    ui.label(RichText::new(*desc).size(9.0).color(MUTED));
                                    ui.add_space(4.0);
                                }
                            });
                            Self::card(&mut cols[1], |ui| {
                                let names = ["General Patch Settings","Graphics Adjustments","Weather FX","Rain FX","Track Adjustments","Car Instruments","New AI Behavior","GUI","Extra FX","Smart Shadows","Lighting FX","Particles FX","Tyres FX","General Patch"];
                                let selected = names[self.csp_category.min(names.len()-1)];
                                ui.heading(RichText::new(selected).size(15.0));
                                ui.separator();
                                match self.csp_category {
                                    2 => {
                                        ui.checkbox(&mut self.weather_fx, "Enable WeatherFX");
                                        ui.label(RichText::new("Controla BASIC / ENABLED em weather_fx.ini.").size(9.5).color(MUTED));
                                    }
                                    3 => {
                                        ui.checkbox(&mut self.rain_fx, "Enable RainFX");
                                        ui.label(RichText::new("Controla BASIC / ENABLED em rain_fx.ini.").size(9.5).color(MUTED));
                                    }
                                    1 | 8 | 9 | 10 | 11 | 12 => {
                                        let mut reflections = true;
                                        let mut particles = true;
                                        ui.checkbox(&mut reflections, "Enhanced reflections");
                                        ui.checkbox(&mut particles, "Advanced particles");
                                        labeled_slider(ui, "Qualidade de iluminação", 3.0, 0.0..=5.0, "/5");
                                    }
                                    6 => {
                                        let mut ai = true;
                                        ui.checkbox(&mut ai, "Enable extended AI behavior");
                                        labeled_slider(ui, "Agressividade da IA", 50.0, 0.0..=100.0, "%");
                                    }
                                    0 | 4 | 5 | 7 | 13 => {
                                        ui.label(RichText::new("Opções desta categoria serão carregadas do manifesto e dos arquivos INI do CSP.").size(10.0).color(MUTED));
                                        info_row(ui, "Arquivo de configuração", "A identificar");
                                    }
                                    _ => {
                                        ui.label(RichText::new("Este módulo ainda não possui controles definidos. A interface real será montada a partir das opções disponíveis na versão instalada do CSP.").size(10.0).color(MUTED));
                                    }
                                }
                                ui.add_space(10.0);
                                ui.separator();
                                info_row(ui, "Estado da extensão", if detected { "Instalada" } else { "Não detectada" });
                                info_row(ui, "Versão", self.installation.as_ref().and_then(|ac| ac.csp_version.as_deref()).unwrap_or("Não identificada"));
                                info_row(ui, "Manifesto", "extension/config/data_manifest.ini");
                                info_row(ui, "Preferências", "Documents/Assetto Corsa/cfg/extension");
                                if self.csp_category == 2 || self.csp_category == 3 {
                                    let (filename, enabled) = if self.csp_category == 2 {
                                        ("weather_fx.ini", self.weather_fx)
                                    } else {
                                        ("rain_fx.ini", self.rain_fx)
                                    };
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if ui.button("Aplicar ao CSP").clicked() {
                                            self.apply_csp_toggle(filename, enabled);
                                        }
                                        if ui.button("Restaurar original").clicked() {
                                            self.restore_csp_toggle(filename);
                                        }
                                    });
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new("WeatherFX e RainFX leem e gravam o sinalizador BASIC / ENABLED nos respectivos INI, com backup restaurável. As demais categorias continuam em modo demonstrativo e não alteram arquivos do CSP.").size(10.0).color(MUTED));
                    }
                    SettingsPage::Content=>{
                        ui.label(RichText::new("BIBLIOTECAS").size(9.0).strong().color(ACCENT));
                        for (name,path) in [("Carros","content/cars"),("Pistas","content/tracks"),("Apps","apps"),("Clima","weather"),("Showrooms","showroom")] {info_row(ui,name,path);}
                        ui.separator();
                        ui.checkbox(&mut self.show_disabled_content, "Exibir conteúdo desativado");
                        info_row(ui, "Pré-visualizações", "Ativas nas bibliotecas compatíveis");
                        ui.label(RichText::new("Cache, favoritos, tags e regras de organização serão configurados aqui.").size(10.0).color(MUTED));
                    }
                    SettingsPage::Developer=>{
                        ui.label(RichText::new("DIAGNÓSTICO").size(9.0).strong().color(ACCENT));
                        info_row(ui,"Versão",env!("CARGO_PKG_VERSION"));info_row(ui,"Interface","egui / eframe");info_row(ui,"Plataforma","Windows / Wine");info_row(ui,"Instalação AC",if self.installation.is_some(){"Disponível"}else{"Ausente"});
                        ui.separator();if ui.button("↻ Atualizar diagnóstico").clicked(){self.refresh_detection();}
                        ui.label(RichText::new("Logs locais, exportação de diagnóstico e relatório de compatibilidade serão adicionados nesta seção.").size(10.0).color(MUTED));
                    }
                }
                ui.add_space(14.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Restaurar aparência padrão").clicked() {
                        self.ui_scale = 1.0;
                        self.show_advanced = false;
                        self.status_message = "Escala e opções avançadas restauradas aos valores padrão.".into();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("ESCALA APLICADA AUTOMATICAMENTE").size(9.0).color(MUTED));
                    });
                });
        });
    }

    fn content_page(&mut self, ui: &mut egui::Ui, title: &str, subtitle: &str, tabs: &[&str]) {
        let installed_count = self.cars_cache.len() + self.tracks_cache.len();
        let disabled_count = self.cars_cache.iter().chain(self.tracks_cache.iter())
            .filter(|entry| !entry.enabled).count();
        let active_count = installed_count.saturating_sub(disabled_count);
        self.header(ui, title, subtitle);
        let active_tab = match title {
            "Clima" => self.weather_tab,
            "Showrooms" => self.showroom_tab,
            "Aplicativos" => self.apps_tab,
            "Downloads" => self.downloads_tab,
            _ => self.content_tab,
        };
        let _ = tabs;
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_sized(
                [ui.available_width().min(300.0), 30.0],
                egui::TextEdit::singleline(&mut self.section_search).hint_text("Pesquisar nesta seção..."),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("⋯", |ui| {
                    if ui.button("Limpar pesquisa").clicked() {
                        self.section_search.clear();
                        ui.close_menu();
                    }
                    if ui.button("Reexaminar instalação").clicked() {
                        self.refresh_detection();
                        ui.close_menu();
                    }
                });
                ui.add_enabled(false, egui::Button::new("＋ Adicionar"))
                    .on_hover_text("O instalador de conteúdo ainda não está conectado.");
                if ui.button("↻ Atualizar").clicked() {
                    self.refresh_detection();
                }
            });
        });
        ui.add_space(12.0);

        match title {
            "Gerenciador de conteúdo" => {
                ui.columns(4, |cols| {
                    Self::stat_card(&mut cols[0], "INSTALADOS", &installed_count.to_string(), "Carros e pistas indexados");
                    Self::stat_card(&mut cols[1], "ATIVOS", &active_count.to_string(), "Pastas sem sufixo -off");
                    Self::stat_card(&mut cols[2], "DESATIVADOS", &disabled_count.to_string(), "Pastas com sufixo -off");
                    Self::stat_card(&mut cols[3], "ATUALIZAÇÕES", "—", "Fontes remotas não configuradas");
                });
                ui.add_space(12.0);
                match active_tab {
                    0 => {
                        let car_count = self.cars_cache.len();
                        let track_count = self.tracks_cache.len();
                        let skin_count = self.cars_cache.iter().map(|entry| entry.variants.len()).sum::<usize>();
                        let weather_count = if self.installation.is_some() { self.weather_options.len() } else { 0 };
                        let showroom_count = "Abrir biblioteca";
                        let app_count = "Explorar aplicativos";
                        let library_items = vec![
                            ("▣".to_owned(), "Carros".to_owned(), "Veículos e variantes instaladas".to_owned(), "content/cars".to_owned(), format!("{car_count} carros"), Page::Cars),
                            ("▤".to_owned(), "Pistas".to_owned(), "Circuitos e layouts detectados".to_owned(), "content/tracks".to_owned(), format!("{track_count} pistas"), Page::Tracks),
                            ("◈".to_owned(), "Skins".to_owned(), "Pinturas vinculadas aos carros".to_owned(), "content/cars/*/skins".to_owned(), format!("{skin_count} skins"), Page::Cars),
                            ("☁".to_owned(), "Clima".to_owned(), "Presets locais de tempo e céu".to_owned(), "content/weather".to_owned(), format!("{weather_count} presets"), Page::Weather),
                            ("▧".to_owned(), "Showrooms".to_owned(), "Ambientes encontrados na instalação".to_owned(), "content/showroom".to_owned(), showroom_count.to_owned(), Page::Showrooms),
                            ("⚙".to_owned(), "Aplicativos".to_owned(), "Apps Python e Lua encontrados".to_owned(), "apps / extension/lua/apps".to_owned(), app_count.to_owned(), Page::Apps),
                        ];
                        let query = self.section_search.trim().to_ascii_lowercase();
                        let visible_items = library_items.iter()
                            .filter(|(_, label, desc, path, _, _)| {
                                query.is_empty()
                                    || label.to_ascii_lowercase().contains(&query)
                                    || desc.to_ascii_lowercase().contains(&query)
                                    || path.to_ascii_lowercase().contains(&query)
                            })
                            .cloned()
                            .collect::<Vec<_>>();

                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.heading(RichText::new("Bibliotecas instaladas").size(15.0));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{} CATEGORIAS", visible_items.len())).size(9.0).strong().color(ACCENT));
                                });
                            });
                            ui.separator();
                            if visible_items.is_empty() {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(16.0);
                                    ui.label(RichText::new("Nenhuma categoria corresponde à pesquisa.").size(10.0).color(MUTED));
                                    ui.add_space(16.0);
                                });
                            } else {
                                ui.columns(3, |cards| {
                                    for (index, (icon, label, desc, path, count, page)) in visible_items.iter().enumerate() {
                                        Self::card(&mut cards[index % 3], |ui| {
                                            ui.set_min_height(126.0);
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(icon).size(25.0).strong().color(ACCENT));
                                                ui.vertical(|ui| {
                                                    ui.label(RichText::new(label).strong().size(12.0).color(TEXT));
                                                    ui.label(RichText::new(count).size(9.0).strong().color(ACCENT));
                                                });
                                            });
                                            ui.add_space(5.0);
                                            ui.label(RichText::new(desc).size(9.5).color(MUTED));
                                            ui.label(RichText::new(path).size(8.0).monospace().color(MUTED));
                                            ui.add_space(5.0);
                                            if ui.add_sized([ui.available_width(), 24.0], egui::Button::new("Abrir biblioteca")).clicked() {
                                                self.page = *page;
                                            }
                                        });
                                        cards[index % 3].add_space(8.0);
                                    }
                                });
                            }
                        });
                        ui.add_space(10.0);
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.heading(RichText::new("Estado da instalação").size(15.0));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(if self.installation.is_some() { "● CONECTADA" } else { "○ DESCONECTADA" })
                                        .size(9.0).strong().color(if self.installation.is_some() { GREEN } else { MUTED }));
                                });
                            });
                            ui.separator();
                            ui.columns(4, |cols| {
                                Self::stat_card(&mut cols[0], "CARROS", &car_count.to_string(), "Indexados");
                                Self::stat_card(&mut cols[1], "PISTAS", &track_count.to_string(), "Indexadas");
                                Self::stat_card(&mut cols[2], "SKINS", &skin_count.to_string(), "Encontradas");
                                Self::stat_card(&mut cols[3], "CLIMA", &weather_count.to_string(), "Presets");
                            });
                            ui.add_space(7.0);
                            let installation_path = self.installation.as_ref()
                                .map(|installation| installation.root.display().to_string())
                                .unwrap_or_else(|| "Não detectado".to_owned());
                            ui.columns(2, |cols| {
                                info_row(&mut cols[0], "Diretório do jogo", &installation_path);
                                info_row(&mut cols[1], "Itens desativados", &disabled_count.to_string());
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("{showroom_count} showrooms e {app_count} diretórios de aplicativos foram encontrados nas pastas locais. A análise de conflitos ainda não está disponível.")).size(9.5).color(MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("↻  Reexaminar bibliotecas").clicked() {
                                    self.refresh_detection();
                                }
                            });
                        });
                    }
                    1 => {
                        Self::card(ui, |ui| {
                            ui.heading(RichText::new("Verificação de atualizações").size(15.0));
                            ui.separator();
                            ui.label(RichText::new("Nenhuma fonte de atualização foi configurada.").strong());
                            ui.label(RichText::new("O GC Launcher não consulta servidores nem baixa conteúdo nesta versão.").size(10.0).color(MUTED));
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if ui.button("↻ Verificar conteúdo local").clicked() {
                                    self.refresh_detection();
                                }
                                ui.add_enabled(false, egui::Button::new("Fontes de atualização"))
                                    .on_hover_text("Fontes remotas ainda não foram configuradas.");
                            });
                        });
                        ui.add_space(10.0);
                        Self::card(ui, |ui| {
                            ui.label(RichText::new("FONTES E CANAIS").size(9.0).strong().color(ACCENT));
                            info_row(ui, "Repositórios", "Não configurados");
                            info_row(ui, "Atualização automática", "Desativada");
                            info_row(ui, "Verificação de integridade", "Pendente");
                        });
                    }
                    2 => {
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.heading(RichText::new("Análise de conflitos").size(15.0));
                                ui.separator();
                                ui.vertical_centered(|ui| {
                                    ui.add_space(18.0);
                                    ui.label(RichText::new("◇").size(32.0).color(MUTED));
                                    ui.label(RichText::new("Nenhuma análise disponível").strong());
                                    ui.label(RichText::new("Os conflitos só serão listados depois que um pacote real for analisado.").size(10.0).color(MUTED));
                                    ui.add_space(12.0);
                                });
                                info_row(ui, "Carros e pistas", "Indexados");
                                info_row(ui, "Arquivos de instalação", "Não analisados");
                                info_row(ui, "Conflitos encontrados", "—");
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.heading(RichText::new("Política de instalação").size(15.0));
                                ui.separator();
                                for (name, detail, state) in [
                                    ("Backup antes de substituir", "O instalador deverá preservar uma cópia dos arquivos.", "PENDENTE"),
                                    ("Sobrescrita automática", "Não substituir arquivos sem análise e confirmação.", "DESATIVADA"),
                                    ("Arquivos não reconhecidos", "Preservar arquivos fora do manifesto do pacote.", "PLANEJADO"),
                                ] {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(name).strong().size(11.0));
                                            ui.label(RichText::new(detail).size(9.5).color(MUTED));
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new(state).size(8.5).strong().color(MUTED));
                                        });
                                    });
                                    ui.separator();
                                }
                                ui.label(RichText::new("Estas regras descrevem o comportamento esperado do futuro instalador; ainda não são aplicadas a arquivos locais.").size(10.0).color(MUTED));
                            });
                        });
                    }
                    _ => {
                        Self::card(ui, |ui| {
                            ui.heading(RichText::new("Histórico de instalações").size(15.0));
                            ui.separator();
                            ui.vertical_centered(|ui| {
                                ui.add_space(18.0);
                                ui.label(RichText::new("▤").size(32.0).color(ACCENT));
                                ui.label(RichText::new("Nenhuma instalação registrada").strong());
                                ui.label(RichText::new("Quando o instalador estiver conectado, cada operação exibirá origem, destino, horário e resultado.").size(10.0).color(MUTED));
                                ui.add_space(18.0);
                            });
                        });
                    }
                }
                ui.add_space(12.0);
                Self::card(ui, |ui| {
                    ui.label(RichText::new("INSTALADOR DE CONTEÚDO").size(9.0).strong().color(ACCENT));
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Adicionar mod ou pacote local").strong());
                            ui.label(RichText::new("ZIP, 7z e pastas extraídas serão analisados antes da instalação.").size(10.0).color(MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let _ = ui.add_enabled(false, egui::Button::new("＋  Selecionar arquivo"));
                        });
                    });
                    ui.add_space(7.0);
                    ui.label(RichText::new("A seleção de arquivos e a instalação transacional ainda não estão implementadas.").size(10.0).color(MUTED));
                });
            }
            "Clima" => {
                let query = self.section_search.trim().to_ascii_lowercase();
                let installation_detected = self.installation.is_some();
                let weather_items = if installation_detected {
                    self.weather_options.iter()
                        .filter(|value| query.is_empty()
                            || value.to_ascii_lowercase().contains(&query)
                            || weather_label(value).to_ascii_lowercase().contains(&query))
                        .cloned()
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                let total_presets = if installation_detected { self.weather_options.len() } else { 0 };
                let csp_detected = self.installation.as_ref().is_some_and(|installation| installation.has_csp);
                let csp_version = self.installation.as_ref()
                    .and_then(|installation| installation.csp_version.clone())
                    .unwrap_or_else(|| "Não identificada".into());
                let installation_root = self.installation.as_ref().map(|installation| installation.root.clone());
                let manifest_exists = self.installation.as_ref()
                    .is_some_and(|installation| installation.has_csp_manifest);
                let weather_entries = weather_items.iter().map(|name| {
                    let preview = self.weather_preview_cache
                        .get(&name.to_ascii_lowercase())
                        .cloned()
                        .flatten();
                    (name.clone(), preview)
                }).collect::<Vec<_>>();

                match self.weather_tab {
                    0 => {
                        ui.columns(3, |cols| {
                            Self::stat_card(&mut cols[0], "WEATHERFX", if self.weather_fx { "Ativo" } else { "Inativo" }, "Estado no launcher");
                            Self::stat_card(&mut cols[1], "RAINFX", if self.rain_fx { "Ativo" } else { "Inativo" }, "Estado no launcher");
                            Self::stat_card(&mut cols[2], "PRESETS", &total_presets.to_string(), "Presets encontrados");
                        });
                        ui.add_space(12.0);
                        ui.columns(2, |cols| {
                            Self::card(&mut cols[0], |ui| {
                                ui.horizontal(|ui| {
                                    ui.heading(RichText::new("Biblioteca de clima").size(15.0));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(format!("{} / {} PRESETS", weather_items.len(), total_presets)).size(9.0).strong().color(ACCENT));
                                    });
                                });
                                ui.separator();
                                ui.label(RichText::new("Selecione um preset instalado para a próxima sessão do Quick Drive.").size(10.0).color(MUTED));
                                ui.add_space(7.0);
                                if weather_items.is_empty() {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(14.0);
                                        ui.label(RichText::new(if !installation_detected {
                                            "Instalação do Assetto Corsa não conectada"
                                        } else if total_presets == 0 {
                                            "Nenhum preset de clima encontrado"
                                        } else {
                                            "Nenhum preset corresponde à pesquisa"
                                        }).strong());
                                        ui.label(RichText::new(if !installation_detected {
                                            "Conecte a pasta do jogo para consultar os presets instalados."
                                        } else if total_presets == 0 {
                                            "Não foram encontrados diretórios em content/weather ou extension/weather."
                                        } else {
                                            "Limpe ou altere o texto da pesquisa para ver outros presets."
                                        }).size(10.0).color(MUTED));
                                        ui.add_space(14.0);
                                    });
                                } else {
                                    ui.columns(2, |cards| {
                                        for (index, (value, preview)) in weather_entries.iter().enumerate() {
                                            let selected = self.drive_weather.eq_ignore_ascii_case(value);
                                            let selected_fill = if selected {
                                                Color32::from_rgb(35, 48, 61)
                                            } else {
                                                PANEL
                                            };
                                            let selected_stroke = if selected {
                                                Stroke::new(1.2, ACCENT)
                                            } else {
                                                Stroke::new(1.0, BORDER)
                                            };
                                            egui::Frame::none()
                                                .fill(selected_fill)
                                                .stroke(selected_stroke)
                                                .rounding(6.0)
                                                .inner_margin(egui::Margin::same(7.0))
                                                .show(&mut cards[index % 2], |ui| {
                                                    ui.set_width(ui.available_width());
                                                    self.draw_content_preview(
                                                        ui,
                                                        preview.as_ref(),
                                                        "WEATHER PREVIEW",
                                                        Vec2::new(ui.available_width(), 78.0),
                                                        Page::Weather,
                                                    );
                                                    ui.add_space(5.0);
                                                    ui.label(RichText::new(weather_label(value)).strong().size(10.5).color(TEXT));
                                                    ui.label(RichText::new(value).size(8.0).monospace().color(MUTED));
                                                    ui.add_space(4.0);
                                                    if ui.add_sized(
                                                        [ui.available_width(), 24.0],
                                                        egui::Button::new(if selected { "✓  Selecionado" } else { "Usar preset" }),
                                                    ).clicked() {
                                                        self.drive_weather = value.clone();
                                                        self.drive_random_weather = false;
                                                        self.status_message = format!("Preset de clima selecionado: {}", weather_label(value));
                                                    }
                                                });
                                            cards[index % 2].add_space(7.0);
                                        }
                                    });
                                }
                                ui.add_space(6.0);
                                if ui.add_sized([ui.available_width(), 29.0], egui::Button::new("Abrir Quick Drive")).clicked() {
                                    self.page = Page::Drive;
                                }
                            });
                            Self::card(&mut cols[1], |ui| {
                                ui.heading(RichText::new("Condições da sessão").size(15.0));
                                ui.separator();
                                let time_label = if self.drive_random_time {
                                    "Aleatório".to_owned()
                                } else {
                                    format!("{:02.0}:00", self.drive_time.floor())
                                };
                                let ambient_temperature_label = if self.drive_random_temperature {
                                    "Aleatória".to_owned()
                                } else {
                                    format!("{:.0} °C", self.drive_temperature)
                                };
                                let road_temperature_label = if self.drive_custom_road_temperature {
                                    format!("{:.0} °C", self.drive_road_temperature)
                                } else {
                                    "Automática".to_owned()
                                };
                                let wind_label = if self.drive_random_wind_speed {
                                    "Variável".to_owned()
                                } else {
                                    format!("{:.0} km/h", self.drive_wind_speed)
                                };
                                info_row(ui, "Preset", weather_label(&self.drive_weather));
                                info_row(ui, "Horário", &time_label);
                                info_row(ui, "Temperatura ambiente", &ambient_temperature_label);
                                info_row(ui, "Temperatura da pista", &road_temperature_label);
                                info_row(ui, "Vento", &wind_label);
                                info_row(ui, "Estado da pista", &self.drive_track_state);
                                ui.add_space(10.0);
                                ui.label(RichText::new("Valores atualmente selecionados para o Quick Drive.").size(9.5).color(MUTED));
                                ui.add_space(5.0);
                                if ui.add_sized([ui.available_width(), 29.0], egui::Button::new("Editar condições no Quick Drive")).clicked() {
                                    self.page = Page::Drive;
                                }
                            });
                        });
                    }
                    1 => {
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("CUSTOM SHADERS PATCH").size(9.0).strong().color(ACCENT));
                                    ui.heading(RichText::new("WeatherFX").size(20.0));
                                    ui.label(RichText::new("Sistema de clima dinâmico do CSP").size(10.0).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(if csp_detected { "● CSP DETECTADO" } else { "○ CSP NÃO DETECTADO" })
                                        .size(9.0).strong().color(if csp_detected { GREEN } else { MUTED }));
                                });
                            });
                            ui.separator();
                            ui.columns(3, |cols| {
                                info_row(&mut cols[0], "Estado no launcher", if self.weather_fx { "Habilitado" } else { "Desabilitado" });
                                info_row(&mut cols[1], "Versão CSP", &csp_version);
                                info_row(&mut cols[2], "Manifesto", if manifest_exists { "Encontrado" } else { "Não encontrado" });
                            });
                            ui.add_space(10.0);
                            ui.label(RichText::new("A leitura e gravação das opções reais do WeatherFX ainda não está conectada. O estado acima representa apenas a preferência mantida pela interface.").size(10.0).color(MUTED));
                            ui.add_space(8.0);
                            if ui.button("Abrir configurações do CSP").clicked() {
                                self.page = Page::Settings;
                                self.settings_page = SettingsPage::Csp;
                            }
                        });
                    }
                    2 => {
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("CUSTOM SHADERS PATCH").size(9.0).strong().color(ACCENT));
                                    ui.heading(RichText::new("RainFX").size(20.0));
                                    ui.label(RichText::new("Chuva, spray e superfície molhada").size(10.0).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(if csp_detected { "● CSP DETECTADO" } else { "○ CSP NÃO DETECTADO" })
                                        .size(9.0).strong().color(if csp_detected { GREEN } else { MUTED }));
                                });
                            });
                            ui.separator();
                            ui.columns(3, |cols| {
                                info_row(&mut cols[0], "Estado no launcher", if self.rain_fx { "Habilitado" } else { "Desabilitado" });
                                info_row(&mut cols[1], "Versão CSP", &csp_version);
                                info_row(&mut cols[2], "Manifesto", if manifest_exists { "Encontrado" } else { "Não encontrado" });
                            });
                            ui.add_space(10.0);
                            ui.label(RichText::new("O controle real de RainFX precisa ser ligado aos arquivos de configuração da versão instalada do CSP. Nenhum arquivo do jogo foi alterado por esta tela.").size(10.0).color(MUTED));
                            ui.add_space(8.0);
                            if ui.button("Abrir configurações do CSP").clicked() {
                                self.page = Page::Settings;
                                self.settings_page = SettingsPage::Csp;
                            }
                        });
                    }
                    _ => {
                        Self::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("INTEGRAÇÕES DE CLIMA").size(9.0).strong().color(ACCENT));
                                    ui.heading(RichText::new("Pure / Sol").size(20.0));
                                    ui.label(RichText::new("Pacotes de clima e iluminação").size(10.0).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let packages_detected = self.installation.as_ref()
                                        .is_some_and(|installation| installation.has_pure || installation.has_sol);
                                    ui.label(RichText::new(if packages_detected { "PACOTE(S) DETECTADO(S)" } else { "NENHUM PACOTE DETECTADO" })
                                        .size(9.0).strong().color(if packages_detected { GREEN } else { MUTED }));
                                });
                            });
                            ui.separator();
                            info_row(ui, "CSP", if csp_detected { "Detectado" } else { "Não detectado" });
                            info_row(ui, "Versão CSP", &csp_version);
                            info_row(ui, "Pure", if self.installation.as_ref().is_some_and(|installation| installation.has_pure) { "Detectado" } else { "Não detectado" });
                            info_row(ui, "Sol", if self.installation.as_ref().is_some_and(|installation| installation.has_sol) { "Detectado" } else { "Não detectado" });
                            info_row(ui, "Weather presets", &total_presets.to_string());
                            if let Some(root) = &installation_root {
                                let weather_presets_path = root.join("content").join("weather").display().to_string();
                                let csp_config_path = root.join("extension").join("config").display().to_string();
                                ui.add_space(7.0);
                                info_row(ui, "Pasta de presets", &weather_presets_path);
                                info_row(ui, "Configuração CSP", &csp_config_path);
                            }
                            ui.add_space(9.0);
                            ui.label(RichText::new("A detecção procura diretórios Pure e Sol nos locais conhecidos de pacotes de clima. A presença do CSP, isoladamente, não é tratada como prova de que esses pacotes estejam instalados.").size(10.0).color(MUTED));
                        });
                    }
                }
            }
            "Showrooms" => {
                let showroom_entries = Arc::clone(&self.showroom_cache);
                let showroom_count = showroom_entries.len();
                let query = self.section_search.trim().to_ascii_lowercase();
                let visible_showrooms = showroom_entries.iter()
                    .filter(|(name, path, _)| {
                        query.is_empty()
                            || name.to_ascii_lowercase().contains(&query)
                            || path.to_string_lossy().to_ascii_lowercase().contains(&query)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                let showroom_folder = self.installation.as_ref()
                    .map(|installation| installation.root.join("content").join("showroom"));

                ui.horizontal(|ui| {
                    ui.label(RichText::new("AMBIENTES INSTALADOS").size(9.0).strong().color(ACCENT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} / {} SHOWROOMS", visible_showrooms.len(), showroom_count)).size(9.0).color(MUTED));
                    });
                });
                ui.add_space(9.0);

                if visible_showrooms.is_empty() {
                    Self::card(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(RichText::new("▧").size(38.0).color(MUTED));
                            ui.add_space(7.0);
                            ui.heading(RichText::new(if self.installation.is_some() {
                                if showroom_count == 0 { "Nenhum showroom encontrado" } else { "Nenhum resultado para esta pesquisa" }
                            } else {
                                "Instalação não conectada"
                            }).size(16.0));
                            ui.label(RichText::new(if self.installation.is_some() {
                                if showroom_count == 0 {
                                    "O scanner não encontrou pastas de ambientes em content/showroom."
                                } else {
                                    "Limpe ou altere a pesquisa para ver outros showrooms."
                                }
                            } else {
                                "Conecte uma instalação do Assetto Corsa para indexar os ambientes."
                            }).size(10.0).color(MUTED));
                            ui.add_space(12.0);
                            if let Some(path) = &showroom_folder {
                                ui.label(RichText::new(path.display().to_string()).size(9.0).monospace().color(MUTED));
                            }
                            if ui.button("↻  Atualizar instalação").clicked() {
                                self.refresh_detection();
                            }
                            ui.add_space(18.0);
                        });
                    });
                } else {
                    ui.columns(3, |columns| {
                        for (index, (name, path, preview)) in visible_showrooms.iter().enumerate() {
                            let selected = self.selected_showroom == *name;
                            egui::Frame::none()
                                .fill(if selected { Color32::from_rgb(35, 48, 61) } else { PANEL })
                                .stroke(if selected { Stroke::new(1.3, ACCENT) } else { Stroke::new(1.0, BORDER) })
                                .rounding(7.0)
                                .inner_margin(egui::Margin::same(8.0))
                                .show(&mut columns[index % 3], |ui| {
                                    self.draw_content_preview(
                                        ui,
                                        preview.as_ref(),
                                        "SHOWROOM PREVIEW",
                                        Vec2::new(ui.available_width(), 112.0),
                                        Page::Showrooms,
                                    );
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(name).strong().size(11.0).color(TEXT));
                                    ui.label(RichText::new(path.file_name().unwrap_or_default().to_string_lossy()).size(8.5).monospace().color(MUTED));
                                    if ui.add_sized(
                                        [ui.available_width(), 27.0],
                                        egui::Button::new(if selected { "✓  Selecionado" } else { "Selecionar ambiente" }),
                                    ).clicked() {
                                        self.selected_showroom = name.clone();
                                        self.status_message = format!("Showroom selecionado: {name}");
                                    }
                                });
                            columns[index % 3].add_space(9.0);
                        }
                    });
                    ui.add_space(12.0);
                    let selected = visible_showrooms.iter()
                        .find(|(name, _, _)| name == &self.selected_showroom);
                    Self::card(ui, |ui| {
                        ui.heading(RichText::new("Detalhes do ambiente").size(15.0));
                        ui.separator();
                        if let Some((name, path, preview)) = selected {
                            ui.columns(2, |cols| {
                                let preview_size = Vec2::new(cols[0].available_width(), 150.0);
                                self.draw_content_preview(
                                    &mut cols[0],
                                    preview.as_ref(),
                                    "SHOWROOM PREVIEW",
                                    preview_size,
                                    Page::Showrooms,
                                );
                                let showroom_directory = path.display().to_string();
                                info_row(&mut cols[1], "Showroom", name);
                                info_row(&mut cols[1], "Diretório", &showroom_directory);
                                info_row(&mut cols[1], "Prévia de imagem", if preview.is_some() { "Encontrada" } else { "Não encontrada" });
                                info_row(&mut cols[1], "Visualização 3D", "Não disponível no launcher");
                            });
                        } else {
                            ui.label(RichText::new("Selecione um ambiente para visualizar seus detalhes.").size(10.0).color(MUTED));
                        }
                    });
                }
            }
            "Aplicativos" => {
                let installation_root = self.installation.as_ref().map(|installation| installation.root.clone());
                let mut search_roots: Vec<(String, std::path::PathBuf)> = Vec::new();
                if let Some(root) = &installation_root {
                    match self.apps_tab {
                        0 => search_roots.push(("Python".into(), root.join("apps").join("python"))),
                        1 => {
                            search_roots.push(("Lua".into(), root.join("apps").join("lua")));
                            search_roots.push(("Lua".into(), root.join("extension").join("lua").join("apps")));
                        }
                        _ => search_roots.push(("Ferramenta".into(), root.join("apps"))),
                    }
                }
                let query = self.section_search.trim().to_ascii_lowercase();
                let visible_apps = self.app_cache.iter()
                    .filter(|(kind, name, path, _, _)| {
                        let category_matches = match self.apps_tab {
                            0 => kind == "Python",
                            1 => kind == "Lua",
                            _ => kind == "Ferramenta",
                        };
                        category_matches && (query.is_empty()
                            || name.to_ascii_lowercase().contains(&query)
                            || path.to_string_lossy().to_ascii_lowercase().contains(&query))
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                let app_items = visible_apps.clone();
                let app_count = visible_apps.len();
                let total_files = visible_apps.iter().map(|(_, _, _, count, _)| *count).sum::<usize>();

                ui.columns(3, |cols| {
                    Self::stat_card(&mut cols[0], "APLICATIVOS", &app_count.to_string(), "Pastas encontradas");
                    Self::stat_card(&mut cols[1], "ARQUIVOS", &total_files.to_string(), "Arquivos no nível principal");
                    Self::stat_card(&mut cols[2], "PESQUISA", if query.is_empty() { "Todas" } else { "Filtrada" }, "Biblioteca local");
                });
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new(match self.apps_tab {
                        0 => "APLICATIVOS PYTHON",
                        1 => "APLICATIVOS LUA",
                        _ => "FERRAMENTAS LOCAIS",
                    }).size(9.0).strong().color(ACCENT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{app_count} ENCONTRADOS")).size(9.0).color(MUTED));
                    });
                });
                ui.add_space(8.0);

                if visible_apps.is_empty() {
                    Self::card(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(20.0);
                            ui.label(RichText::new("▧").size(34.0).color(MUTED));
                            ui.heading(RichText::new(if installation_root.is_none() {
                                "Instalação não conectada"
                            } else if app_items.is_empty() && query.is_empty() {
                                "Nenhum aplicativo encontrado"
                            } else {
                                "Nenhum resultado para esta pesquisa"
                            }).size(15.0));
                            ui.label(RichText::new(if installation_root.is_none() {
                                "Conecte o Assetto Corsa para indexar os aplicativos instalados."
                            } else if app_items.is_empty() && query.is_empty() {
                                "Esta pasta não contém diretórios de aplicativos reconhecidos."
                            } else {
                                "Limpe ou altere a pesquisa para ver outros aplicativos."
                            }).size(10.0).color(MUTED));
                            ui.add_space(8.0);
                            for (_, directory) in &search_roots {
                                ui.label(RichText::new(directory.display().to_string()).size(8.5).monospace().color(MUTED));
                            }
                            ui.add_space(15.0);
                        });
                    });
                } else {
                    ui.columns(3, |columns| {
                        for (index, (kind, name, path, file_count, preview)) in visible_apps.iter().enumerate() {
                            Self::card(&mut columns[index % 3], |ui| {
                                ui.set_min_height(174.0);
                                self.draw_content_preview(
                                    ui,
                                    preview.as_ref(),
                                    if kind == "Python" { "PYTHON APP" } else if kind == "Lua" { "LUA APP" } else { "LOCAL TOOL" },
                                    Vec2::new(ui.available_width(), 92.0),
                                    Page::Apps,
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(if kind == "Python" { "Py" } else if kind == "Lua" { "Lu" } else { "⚙" })
                                        .size(18.0).strong().color(ACCENT));
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(name).strong().size(11.0).color(TEXT));
                                        ui.label(RichText::new(kind).size(9.0).color(MUTED));
                                    });
                                });
                                ui.add_space(4.0);
                                info_row(ui, "Arquivos", &file_count.to_string());
                                ui.label(RichText::new(path.display().to_string()).size(8.0).monospace().color(MUTED));
                            });
                            columns[index % 3].add_space(8.0);
                        }
                    });
                }

                ui.add_space(12.0);
                Self::card(ui, |ui| {
                    ui.heading(RichText::new("Compatibilidade e segurança").size(14.0));
                    ui.separator();
                    ui.columns(3, |cols| {
                        info_row(&mut cols[0], "Python", "Apps locais listados");
                        info_row(&mut cols[1], "Lua", "Caminhos comuns verificados");
                        info_row(&mut cols[2], "Execução", "Não iniciada pelo launcher");
                    });
                    ui.add_space(7.0);
                    ui.label(RichText::new("O GC Launcher apenas indexa e apresenta as pastas encontradas. Ele não executa scripts desconhecidos nem altera os arquivos dos aplicativos.").size(10.0).color(MUTED));
                });
            }
            "Downloads" => {
                ui.label(RichText::new("GC LAUNCHER  /  TRANSFERÊNCIAS").size(9.0).strong().color(ACCENT));
                ui.heading(RichText::new("Downloads").size(23.0).strong().color(TEXT));
                ui.label(RichText::new("Fila de importação, downloads e instalação de conteúdo.").size(10.5).color(MUTED));
                ui.add_space(12.0);

                ui.columns(3, |cols| {
                    Self::stat_card(&mut cols[0], "EM ANDAMENTO", "0", "Sem transferências ativas");
                    Self::stat_card(&mut cols[1], "CONCLUÍDOS", "0", "Nenhuma tarefa nesta sessão");
                    Self::stat_card(&mut cols[2], "FILA", "0", "Nenhum pacote aguardando");
                });
                ui.add_space(12.0);

                Self::card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(RichText::new("⇩").size(48.0).strong().color(ACCENT));
                        ui.add_space(5.0);
                        ui.heading(RichText::new("Sua fila está vazia").size(18.0).strong());
                        ui.label(RichText::new("Quando a importação de pacotes e o gerenciador de downloads forem conectados, as tarefas aparecerão aqui com progresso, velocidade e destino.").size(10.0).color(MUTED));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("▦  Ver conteúdo instalado").clicked() {
                                self.page = Page::Content;
                                self.content_tab = 0;
                                self.section_search.clear();
                            }
                            if ui.button("▣  Explorar carros").clicked() {
                                self.page = Page::Cars;
                            }
                        });
                        ui.add_space(24.0);
                    });
                });
                ui.add_space(12.0);

                ui.label(RichText::new("ESTADO DOS SERVIÇOS").size(9.0).strong().color(MUTED));
                ui.add_space(7.0);
                ui.columns(3, |cols| {
                    Self::card(&mut cols[0], |ui| {
                        ui.label(RichText::new("DOWNLOADS REMOTOS").size(8.5).strong().color(ACCENT));
                        ui.add_space(5.0);
                        ui.label(RichText::new("Não configurado").strong().size(12.0));
                        ui.label(RichText::new("Nenhuma fonte ou repositório remoto foi definido.").size(9.0).color(MUTED));
                    });
                    Self::card(&mut cols[1], |ui| {
                        ui.label(RichText::new("IMPORTAÇÃO LOCAL").size(8.5).strong().color(ACCENT));
                        ui.add_space(5.0);
                        ui.label(RichText::new("Em desenvolvimento").strong().size(12.0));
                        ui.label(RichText::new("Seleção e inspeção segura de ZIP, 7z e pastas ainda não estão disponíveis.").size(9.0).color(MUTED));
                    });
                    Self::card(&mut cols[2], |ui| {
                        ui.label(RichText::new("INSTALAÇÃO").size(8.5).strong().color(ACCENT));
                        ui.add_space(5.0);
                        ui.label(RichText::new("Não iniciada").strong().size(12.0));
                        ui.label(RichText::new("O instalador transacional e o registro de histórico ainda não foram conectados.").size(9.0).color(MUTED));
                    });
                });
            }
            _ => {
                Self::card(ui, |ui| {
                    ui.heading(RichText::new(title).size(15.0));
                    ui.separator();
                    ui.add_space(15.0);
                    ui.label(RichText::new("Esta seção terá sua própria biblioteca, filtros, detalhes e painéis de gerenciamento.").size(11.0).color(MUTED));
                });
            }
        }
    }
}

impl eframe::App for GcLauncherApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Ok(value) = serde_json::to_string(&self.favorite_items) {
            storage.set_string("gc.favorite_items", value);
        }
        storage.set_string("gc.selected_car", self.selected_car.clone());
        storage.set_string("gc.selected_skin", self.selected_skin.clone());
        storage.set_string("gc.selected_track", self.selected_track.clone());
        storage.set_string("gc.selected_layout", self.selected_layout.clone());
        storage.set_string("gc.drive_driver_name", self.drive_driver_name.clone());
        storage.set_string("gc.drive_driver_nationality", self.drive_driver_nationality.clone());
        storage.set_string("gc.drive_setup", self.drive_setup.clone());
        storage.set_string("gc.selected_showroom", self.selected_showroom.clone());
        storage.set_string("gc.session", self.session.to_string());
        storage.set_string("gc.drive_time", self.drive_time.to_string());
        storage.set_string("gc.drive_random_time", self.drive_random_time.to_string());
        storage.set_string("gc.drive_time_multiplier", self.drive_time_multiplier.to_string());
        storage.set_string("gc.drive_temperature", self.drive_temperature.to_string());
        storage.set_string("gc.drive_random_temperature", self.drive_random_temperature.to_string());
        storage.set_string("gc.drive_road_temperature", self.drive_road_temperature.to_string());
        storage.set_string("gc.drive_custom_road_temperature", self.drive_custom_road_temperature.to_string());
        storage.set_string("gc.drive_wind_speed", self.drive_wind_speed.to_string());
        storage.set_string("gc.drive_wind_speed_min", self.drive_wind_speed_min.to_string());
        storage.set_string("gc.drive_wind_speed_max", self.drive_wind_speed_max.to_string());
        storage.set_string("gc.drive_random_wind_speed", self.drive_random_wind_speed.to_string());
        storage.set_string("gc.drive_wind_direction", self.drive_wind_direction.to_string());
        storage.set_string("gc.drive_ballast", self.drive_ballast.to_string());
        storage.set_string("gc.drive_restrictor", self.drive_restrictor.to_string());
        storage.set_string("gc.drive_opponents", self.drive_opponents.to_string());
        storage.set_string("gc.drive_position", self.drive_position.to_string());
        storage.set_string("gc.drive_aggression", self.drive_aggression.to_string());
        storage.set_string("gc.drive_density", self.drive_density.to_string());
        storage.set_string("gc.drive_laps", self.drive_laps.to_string());
        storage.set_string("gc.drive_session_duration", self.drive_session_duration.to_string());
        storage.set_string("gc.drive_weekend_practice_duration", self.drive_weekend_practice_duration.to_string());
        storage.set_string("gc.drive_weekend_qualifying_duration", self.drive_weekend_qualifying_duration.to_string());
        storage.set_string("gc.drive_ai_level", self.drive_ai_level.to_string());
        storage.set_string("gc.drive_ai_level_min", self.drive_ai_level_min.to_string());
        storage.set_string("gc.drive_aggression_min", self.drive_aggression_min.to_string());
        storage.set_string("gc.drive_jump_start_penalty", self.drive_jump_start_penalty.clone());
        storage.set_string("gc.drive_ghost_car", self.drive_ghost_car.to_string());
        storage.set_string("gc.drive_do_not_record_ghost", self.drive_do_not_record_ghost.to_string());
        storage.set_string("gc.drive_ghost_advantage", self.drive_ghost_advantage.to_string());
        storage.set_string("gc.drive_manual_grid", self.drive_manual_grid.to_string());
        storage.set_string("gc.drive_random_position", self.drive_random_position.to_string());
        if let Ok(value) = serde_json::to_string(&self.drive_opponents_grid) {
            storage.set_string("gc.drive_opponents_grid", value);
        }
        storage.set_string("gc.drive_weather", self.drive_weather.clone());
        storage.set_string("gc.drive_random_weather", self.drive_random_weather.to_string());
        storage.set_string("gc.drive_track_state", self.drive_track_state.clone());
        storage.set_string("gc.drive_track_session_start", self.drive_track_session_start.to_string());
        storage.set_string("gc.drive_track_session_transfer", self.drive_track_session_transfer.to_string());
        storage.set_string("gc.drive_track_randomness", self.drive_track_randomness.to_string());
        storage.set_string("gc.drive_track_lap_gain", self.drive_track_lap_gain.to_string());
        storage.set_string("gc.drive_penalties", self.drive_penalties.to_string());
        storage.set_string("gc.drive_specific_controls", self.drive_specific_controls.to_string());
        storage.set_string("gc.drive_tyre_blankets", self.drive_tyre_blankets.to_string());
        storage.set_string("gc.drive_use_custom_data", self.drive_use_custom_data.to_string());
        storage.set_string("gc.drive_extended_physics", self.drive_extended_physics.to_string());
        storage.set_string("gc.drive_start_from", self.drive_start_from.clone());
        storage.set_string("gc.drive_controls_preset", self.drive_controls_preset.clone());
        if let Ok(value) = serde_json::to_string(&self.drive_presets) { storage.set_string("gc.drive_presets", value); }
        storage.set_string("gc.selected_drive_preset", self.selected_drive_preset.map(|index| index.to_string()).unwrap_or_default());
        storage.set_string("gc.show_advanced", self.show_advanced.to_string());
        storage.set_string("gc.show_disabled_content", self.show_disabled_content.to_string());
        storage.set_string("gc.ui_scale", self.ui_scale.to_string());
        storage.set_string("gc.enable_abs", (self.drive_abs_mode != 0).to_string());
        storage.set_string("gc.enable_tc", (self.drive_tc_mode != 0).to_string());
        storage.set_string("gc.drive_abs_mode", self.drive_abs_mode.to_string());
        storage.set_string("gc.drive_tc_mode", self.drive_tc_mode.to_string());
        storage.set_string("gc.auto_clutch", self.auto_clutch.to_string());
        storage.set_string("gc.drive_ideal_line", self.drive_ideal_line.to_string());
        storage.set_string("gc.drive_auto_blip", self.drive_auto_blip.to_string());
        storage.set_string("gc.drive_stability_control", self.drive_stability_control.to_string());
        storage.set_string("gc.drive_auto_brake", self.drive_auto_brake.to_string());
        storage.set_string("gc.drive_auto_shifter", self.drive_auto_shifter.to_string());
        storage.set_string("gc.drive_slipstream", self.drive_slipstream.to_string());
        storage.set_string("gc.fuel", self.fuel.to_string());
        storage.set_string("gc.tyre_wear", self.tyre_wear.to_string());
        storage.set_string("gc.damage", self.damage.to_string());
        storage.set_string("gc.drive_damage_multiplier", self.drive_damage_multiplier.to_string());
        storage.set_string("gc.weather_fx", self.weather_fx.to_string());
        storage.set_string("gc.rain_fx", self.rain_fx.to_string());
        storage.set_string("gc.fullscreen", self.fullscreen.to_string());
        storage.set_string("gc.vsync", self.vsync.to_string());
        storage.set_string("gc.video_resolution", self.video_resolution.clone());
        storage.set_string("gc.video_antialiasing", self.video_antialiasing.clone());
        storage.set_string("gc.video_anisotropic", self.video_anisotropic.clone());
        storage.set_string("gc.video_reflections", self.video_reflections.clone());
        storage.set_string("gc.video_shadows", self.video_shadows.clone());
        storage.set_string("gc.audio_output", self.audio_output.clone());
        storage.set_string("gc.audio_master_volume", self.audio_master_volume.to_string());
        storage.set_string("gc.audio_engine_volume", self.audio_engine_volume.to_string());
        storage.set_string("gc.audio_tyre_volume", self.audio_tyre_volume.to_string());
        storage.set_string("gc.audio_environment_volume", self.audio_environment_volume.to_string());
        storage.set_string("gc.audio_interface_volume", self.audio_interface_volume.to_string());
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_zoom_factor(self.ui_scale.clamp(0.8, 1.4));
        for (generation, cars, tracks, weather, weather_previews, controls, showrooms, apps) in self.content_scan_rx.try_iter() {
            if generation != self.content_scan_generation {
                continue;
            }
            self.cars_cache = Arc::new(cars);
            self.tracks_cache = Arc::new(tracks);
            let mut merged_weather = default_weather_options();
            for option in weather {
                if !merged_weather.iter().any(|known| known.eq_ignore_ascii_case(&option)) {
                    merged_weather.push(option);
                }
            }
            merged_weather.sort_by_key(|name| name.to_ascii_lowercase());
            self.weather_options = Arc::new(merged_weather);
            self.weather_preview_cache = Arc::new(weather_previews);
            if !weather_option_available(&self.weather_options, &self.drive_weather) {
                self.drive_weather = self.weather_options.first().cloned().unwrap_or_else(|| "3_clear".into());
            }
            self.controls_preset_options = controls;
            self.showroom_cache = Arc::new(showrooms);
            self.app_cache = Arc::new(apps);
            self.preview_path_cache.clear();
            ctx.request_repaint();
        }
        let decoded_previews = self.preview_rx.try_iter().collect::<Vec<_>>();
        for (path, decoded) in decoded_previews {
            self.pending_previews.remove(&path);
            if let Some(image) = decoded {
                self.evict_least_recent_preview(&path);
                let texture = ctx.load_texture(
                    path.to_string_lossy(),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                self.preview_textures.insert(path.clone(), texture);
                self.touch_preview_path(&path);
            } else {
                self.preview_failures.insert(path.clone());
                self.touch_preview_path(&path);
            }
        }
        let finished = match self.running_game.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(Some(status)) => Some(Ok(status)),
                Ok(None) => None,
                Err(error) => Some(Err(error.to_string())),
            },
            None => None,
        };
        if let Some(result) = finished {
            self.running_game = None;
            let race_restore = self.race_ini_restore.take().map(RaceIniRestore::restore).unwrap_or(Ok(()));
            let data_restore = self.car_data_restore.take().map(CarDataRestore::restore).unwrap_or(Ok(()));
            let restore_message = match (race_restore, data_restore) {
                (Ok(()), Ok(())) => "Configurações e dados dos carros restaurados.".to_owned(),
                (Err(error), Ok(())) | (Ok(()), Err(error)) => format!("Falha parcial na restauração: {error}"),
                (Err(race_error), Err(data_error)) => format!("Falha na restauração: {race_error}; {data_error}"),
            };
            self.status_message = match result {
                Ok(status) => format!("Assetto Corsa encerrado ({}). {}", status, restore_message),
                Err(error) => format!("Não foi possível acompanhar o processo do jogo: {}. {}", error, restore_message),
            };
        }
        egui::TopBottomPanel::top("top_toolbar")
            .exact_height(48.0)
            .frame(egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.0, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("GC").strong().size(21.0).color(ACCENT));
                    ui.separator();
                    let nav = [
                        (Page::Drive, "DRIVE"),
                        (Page::Showrooms, "MEDIA"),
                        (Page::Cars, "CONTENT"),
                        (Page::Settings, "SETTINGS"),
                        (Page::About, "ABOUT"),
                    ];
                    for (page, label) in nav {
                        let selected = match page {
                            Page::Cars => matches!(
                                self.page,
                                Page::Cars | Page::Tracks | Page::Content | Page::Weather | Page::Apps | Page::Downloads
                            ),
                            _ => self.page == page,
                        };
                        if ui.add_sized(
                            [ui.fonts(|f| f.layout_no_wrap(label.into(), FontId::proportional(10.5), TEXT).size().x + 20.0), 34.0],
                            egui::Button::new(RichText::new(label).strong().size(10.5).color(if selected { ACCENT } else { TEXT }))
                                .fill(if selected { PANEL_ALT } else { Color32::TRANSPARENT })
                                .stroke(if selected { Stroke::new(1.0, ACCENT) } else { Stroke::NONE }),
                        ).clicked() {
                            self.page = if page == Page::Cars { Page::Cars } else { page };
                            if page == Page::Settings {
                                self.settings_page = SettingsPage::General;
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("⚙").on_hover_text("Configurações do launcher").clicked() {
                            self.page = Page::Settings;
                        }
                        if ui.button("↻").on_hover_text("Atualizar biblioteca local").clicked() {
                            self.refresh_detection();
                        }
                        let (connection_label, connection_color) = if self.running_game.is_some() {
                            ("● GAME RUNNING", GREEN)
                        } else if self.installation.is_some() {
                            ("● AC DETECTED", GREEN)
                        } else {
                            ("○ AC NOT FOUND", Color32::from_rgb(225, 166, 83))
                        };
                        ui.label(RichText::new(connection_label).size(9.0).strong().color(connection_color));
                        ui.add_space(6.0);
                    });
                });
            });
        egui::TopBottomPanel::top("context_toolbar")
            .exact_height(34.0)
            .frame(egui::Frame::none().fill(BG).stroke(Stroke::new(1.0, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(12.0);
                    let (items, selected_index): (&[&str], usize) = match self.page {
                        Page::Drive => (&["SINGLE"], 0),
                        Page::Cars | Page::Tracks => (
                            &["Cars", "Tracks", "Weather", "Apps", "Downloads", "Installed"],
                            match self.page {
                                Page::Cars => 0,
                                Page::Tracks => 1,
                                Page::Weather => 2,
                                Page::Apps => 3,
                                Page::Downloads => 4,
                                _ => 5,
                            },
                        ),
                        Page::Content => (
                            &["Installed", "Updates", "Conflicts", "History"],
                            self.content_tab.min(3),
                        ),
                        Page::Weather => (
                            &["Weather", "WeatherFX", "RainFX", "Pure / Sol"],
                            self.weather_tab.min(3),
                        ),
                        Page::Showrooms => (&["Showrooms"], 0),
                        Page::Apps => (
                            &["Python Apps", "Lua Apps", "Tools"],
                            self.apps_tab.min(2),
                        ),
                        Page::Downloads => (&["Downloads"], 0),
                        Page::Settings => {
                            let selected = match self.settings_page {
                                SettingsPage::General => 0,
                                SettingsPage::Assetto => 1,
                                SettingsPage::Controls => 2,
                                SettingsPage::Video => 3,
                                SettingsPage::Audio => 4,
                                SettingsPage::Csp => 5,
                                SettingsPage::Content => 6,
                                SettingsPage::Developer => 7,
                            };
                            (
                                &[
                                    "General",
                                    "Assetto Corsa",
                                    "Controls",
                                    "Video",
                                    "Audio",
                                    "Custom Shaders Patch",
                                    "Content",
                                    "Developer",
                                ],
                                selected,
                            )
                        }
                        Page::About => (&["About"], 0),
                        _ => (&["Overview"], 0),
                    };

                    for (index, label) in items.iter().enumerate() {
                        let active = index == selected_index;
                        let tab_button = egui::Button::new(
                            RichText::new(*label)
                                .size(9.5)
                                .strong()
                                .color(if active { ACCENT } else { MUTED }),
                        )
                        .fill(if active { PANEL_ALT } else { Color32::TRANSPARENT })
                        .stroke(if active {
                            Stroke::new(1.0, ACCENT)
                        } else {
                            Stroke::NONE
                        });
                        if ui.add(tab_button).clicked() {
                            match self.page {
                                Page::Drive => {}
                                Page::Cars | Page::Tracks => {
                                    self.page = match index {
                                        0 => Page::Cars,
                                        1 => Page::Tracks,
                                        2 => Page::Weather,
                                        3 => Page::Apps,
                                        4 => Page::Downloads,
                                        _ => Page::Content,
                                    };
                                    if self.page == Page::Content {
                                        self.content_tab = 0;
                                    }
                                },
                                Page::Content => self.content_tab = index,
                                Page::Weather => self.weather_tab = index,
                                Page::Showrooms => self.showroom_tab = index,
                                Page::Apps => self.apps_tab = index,
                                Page::Downloads => self.downloads_tab = index,
                                Page::Settings => {
                                    self.settings_page = match index {
                                        0 => SettingsPage::General,
                                        1 => SettingsPage::Assetto,
                                        2 => SettingsPage::Controls,
                                        3 => SettingsPage::Video,
                                        4 => SettingsPage::Audio,
                                        5 => SettingsPage::Csp,
                                        6 => SettingsPage::Content,
                                        _ => SettingsPage::Developer,
                                    };
                                }
                                Page::Home => self.page = Page::Drive,
                                Page::About => {},
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("Assetto Corsa").size(10.0).color(MUTED));
                        ui.add_space(10.0);
                    });
                });
            });
        if self.page == Page::Drive {
            egui::TopBottomPanel::top("drive_subtoolbar")
                .exact_height(30.0)
                .frame(egui::Frame::none().fill(BG).stroke(Stroke::new(1.0, BORDER)))
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.add_space(12.0);
                        let quick_tab = egui::Button::new(
                            RichText::new("QUICK")
                                .size(9.5)
                                .strong()
                                .color(ACCENT),
                        )
                        .fill(PANEL_ALT)
                        .stroke(Stroke::new(1.0, ACCENT));
                        ui.add(quick_tab);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new("SINGLE PLAYER").size(9.0).color(MUTED));
                            ui.add_space(12.0);
                        });
                    });
                });
        }
        egui::TopBottomPanel::bottom("status_bar").exact_height(23.0).frame(egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.0,BORDER))).show(ctx,|ui|{ui.horizontal_centered(|ui|{let state_color = if self.running_game.is_some() || self.installation.is_some() {
                GREEN
            } else {
                Color32::from_rgb(225, 166, 83)
            };
            ui.label(RichText::new("●").color(state_color).size(9.0));ui.label(RichText::new(&self.status_message).color(MUTED).size(10.0));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.label(RichText::new("PORTABLE  ·  WINDOWS / WINE").color(MUTED).size(9.0));});});});
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(18.0))).show(ctx,|ui|{
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{match self.page {
                Page::Home=>self.home_page(ui),Page::Cars=>self.library_page(ui,true),Page::Tracks=>self.library_page(ui,false),Page::Drive=>self.drive_page(ui),Page::Settings=>self.settings_page(ui),
                Page::Content=>self.content_page(ui,"Gerenciador de conteúdo","Instalações, mods e conteúdo local",&["Instalados","Atualizações","Conflitos","Histórico"]),
                Page::Weather=>self.content_page(ui,"Clima","WeatherFX, presets e condições",&["Presets","WeatherFX","RainFX","Pure / Sol"]),
                Page::Showrooms=>self.content_page(ui,"Showrooms","Ambientes de apresentação de veículos",&["Todos","Favoritos","Recentes"]),
                Page::Apps=>self.content_page(ui,"Aplicativos","Aplicativos locais e extensões",&["Python","Lua","Ferramentas"]),
                Page::Downloads=>self.content_page(ui,"Downloads","Transferências e instalações",&["Em andamento","Concluídos","Fila"]),
                Page::About=>{self.header(ui,"Sobre o GC Launcher","Informações do projeto");Self::card(ui,|ui|{ui.heading("GC Launcher");ui.label("Versão 0.1.0 · Build de desenvolvimento");ui.label("Launcher independente para Assetto Corsa, desenvolvido em Rust.");ui.label("Projeto não afiliado à Kunos Simulazioni ou ao Content Manager.");});}
            }});
        });
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = Color32::from_rgb(18,20,23);
    style.visuals.faint_bg_color = PANEL_ALT;
    style.visuals.widgets.noninteractive.bg_fill = PANEL;
    style.visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    style.visuals.widgets.inactive.bg_fill = PANEL_ALT;
    style.visuals.widgets.inactive.fg_stroke.color = TEXT;
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(51,62,75);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(43,83,116);
    style.visuals.selection.bg_fill = Color32::from_rgb(42,100,146);
    style.spacing.item_spacing = Vec2::new(8.0,7.0);
    style.spacing.button_padding = Vec2::new(9.0,6.0);
    style.text_styles.insert(egui::TextStyle::Body,FontId::proportional(12.5));
    style.text_styles.insert(egui::TextStyle::Button,FontId::proportional(12.0));
    ctx.set_style(style);
}

fn info_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {ui.label(RichText::new(key).size(11.0).color(MUTED));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.label(RichText::new(value).size(11.0).color(TEXT));});});
}
fn labeled_slider(ui: &mut egui::Ui, label: &str, mut value: f32, range: std::ops::RangeInclusive<f32>, suffix: &str) {
    ui.horizontal(|ui| {ui.label(RichText::new(label).size(11.0).color(MUTED));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.label(RichText::new(format!("{value:.0}{suffix}")).size(11.0).color(TEXT));});});
    ui.add(egui::Slider::new(&mut value,range).show_value(false));
}


#[cfg(test)]
mod quick_drive_tests {
    use super::{scan_weather_options, shuffled_indices, weather_label, QuickDriveOpponent, QuickDrivePreset};
    use std::collections::HashSet;

    #[test]
    fn weather_scan_includes_installed_presets_and_standard_fallbacks() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("gc-weather-{nonce}"));
        let weather = root.join("content").join("weather");
        let extension_weather = root.join("extension").join("weather");
        fs::create_dir_all(weather.join("sol_custom_weather")).unwrap();
        fs::create_dir_all(weather.join("my_rain_preset")).unwrap();
        fs::create_dir_all(weather.join("3_clear")).unwrap();
        fs::create_dir_all(extension_weather.join("pure_weather")).unwrap();
        fs::create_dir_all(extension_weather.join("3_clear")).unwrap();
        fs::write(weather.join("not_a_weather_folder.txt"), "ignored").unwrap();

        let options = scan_weather_options(&root);
        assert!(options.iter().any(|value| value == "sol_custom_weather"));
        assert!(options.iter().any(|value| value == "my_rain_preset"));
        assert!(options.iter().any(|value| value == "pure_weather"));
        assert_eq!(options.iter().filter(|value| value.eq_ignore_ascii_case("3_clear")).count(), 1);
        assert!(!options.iter().any(|value| value == "not_a_weather_folder.txt"));
        assert_eq!(weather_label("4_mid_clear"), "Few clouds");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn generated_opponent_order_contains_each_car_once_before_repeating() {
        let order = shuffled_indices(7, 12345);
        assert_eq!(order.len(), 7);
        assert_eq!(order.iter().copied().collect::<HashSet<_>>().len(), 7);
        assert!(order.iter().all(|index| *index < 7));
        assert!(shuffled_indices(0, 12345).is_empty());
        assert_eq!(shuffled_indices(7, 12345), shuffled_indices(7, 12345));
    }

    #[test]
    fn legacy_presets_receive_defaults_for_new_race_options() {
        let legacy = r#"{
            "name":"Legacy preset",
            "selected_car":"ks_ferrari_sf15t",
            "selected_skin":"default",
            "selected_track":"ks_barcelona",
            "selected_layout":"layout_gp",
            "session":2,
            "time":14.0,
            "temperature":22.0,
            "wind_speed":4.0,
            "wind_direction":180.0,
            "ballast":0.0,
            "restrictor":0.0,
            "opponents":19.0,
            "position":1.0,
            "aggression":50.0,
            "density":80.0,
            "weather":"Clear",
            "track_state":"Optimum",
            "start_from":"Pits",
            "penalties":true,
            "abs":false,
            "traction_control":false,
            "auto_clutch":false,
            "fuel":true,
            "tyre_wear":true,
            "damage":true,
            "tyre_blankets":false,
            "specific_controls":false,
            "custom_data":true,
            "extended_physics":false
        }"#;

        let preset: QuickDrivePreset = serde_json::from_str(legacy)
            .expect("older saved presets must remain readable");

        assert_eq!(preset.laps, 5);
        assert_eq!(preset.session_duration, 20.0);
        assert_eq!(preset.driver_name, "GC Driver");
        assert_eq!(preset.driver_nationality, "");
        assert_eq!(preset.weekend_practice_duration, 10.0);
        assert_eq!(preset.weekend_qualifying_duration, 15.0);
        assert_eq!(preset.ai_level, 90.0);
        assert_eq!(preset.ai_level_min, 85.0);
        assert_eq!(preset.aggression_min, 0.0);
        assert_eq!(preset.jump_start_penalty, "Disabled");
        assert!(!preset.ghost_car);
        assert!(!preset.do_not_record_ghost);
        assert_eq!(preset.ghost_advantage, 0.5);
        assert!(!preset.manual_grid);
        assert!(!preset.random_starting_position);
        assert!(preset.opponents_grid.is_empty());
        assert!(preset.controls_preset.is_empty());
        assert!(!preset.ideal_line);
        assert!(!preset.auto_blip);
        assert_eq!(preset.stability_control, 0.0);
        assert!(!preset.auto_brake);
        assert!(!preset.auto_shifter);
        assert!(preset.slipstream);
        assert!(!preset.random_time);
        assert_eq!(preset.time_multiplier, 1.0);
        assert!(preset.wind_speed_min.is_none());
        assert!(preset.wind_speed_max.is_none());
        assert!(!preset.random_wind_speed);
        assert!(!preset.random_temperature);
        assert!(!preset.random_weather);
        assert!(preset.abs_mode.is_none());
        assert!(preset.traction_control_mode.is_none());
        assert!(!preset.custom_road_temperature);
        assert!(preset.road_temperature.is_none());
        assert!(preset.damage_multiplier.is_none());
    }
    
    #[test]
    fn manual_opponent_roster_round_trips_all_driver_settings() {
        let roster = vec![
            QuickDriveOpponent {
                car_id: "ks_ferrari_sf15t".into(),
                driver_name: "AI Driver 1".into(),
                setup_id: String::new(),
                nationality: "ITA".into(),
                skin_id: "red".into(),
                random_skin: false,
                ai_level: 96.0,
                aggression: 72.0,
                ballast: 15.0,
                restrictor: 3.0,
            },
            QuickDriveOpponent {
                car_id: "ks_mercedes_amg_gt3".into(),
                driver_name: "AI Driver 2".into(),
                setup_id: String::new(),
                nationality: "GBR".into(),
                skin_id: String::new(),
                random_skin: true,
                ai_level: 88.0,
                aggression: 54.0,
                ballast: 0.0,
                restrictor: 0.0,
            },
        ];

        let serialized = serde_json::to_string(&roster).expect("roster should serialize");
        let restored: Vec<QuickDriveOpponent> =
            serde_json::from_str(&serialized).expect("roster should deserialize");

        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].car_id, "ks_ferrari_sf15t");
        assert_eq!(restored[0].driver_name, "AI Driver 1");
        assert_eq!(restored[0].nationality, "ITA");
        assert_eq!(restored[0].skin_id, "red");
        assert!(!restored[0].random_skin);
        assert_eq!(restored[0].ai_level, 96.0);
        assert_eq!(restored[0].aggression, 72.0);
        assert_eq!(restored[0].ballast, 15.0);
        assert_eq!(restored[0].restrictor, 3.0);
    }
}
