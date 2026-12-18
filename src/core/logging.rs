use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

pub fn init() {
    if let Some(path) = log_path() {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "\n--- GC Launcher iniciado ---");
            let _ = writeln!(file, "Versão: {}", env!("CARGO_PKG_VERSION"));
        }
    }
}

fn log_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("gc-launcher.log"))
}
