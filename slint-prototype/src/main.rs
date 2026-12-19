#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    if std::env::var_os("SLINT_BACKEND").is_none() {
        // Software rendering is the compatibility baseline for the first GameHub/Wine test.
        // Set SLINT_BACKEND=winit-femtovg manually to compare the GPU-backed path.
        std::env::set_var("SLINT_BACKEND", "winit-software");
    }

    let ui = QuickDriveTest::new()?;
    ui.run()
}
