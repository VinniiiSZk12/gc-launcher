fn main() {
    let config = slint_build::CompilerConfiguration::new().with_edition((1, 19));
    slint_build::compile_with_config("slint-prototype/ui/quick_drive.slint", config)
        .expect("failed to compile the Slint Quick Drive prototype");
}
