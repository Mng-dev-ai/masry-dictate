fn main() {
    println!("cargo:rerun-if-changed=dialogs.rc");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set("ProductName", "Masry Dictate")
        .set("FileDescription", "Masry Dictate")
        .set_icon("icon.ico")
        .set_manifest_file("app.manifest")
        .add_toolkit_include(true)
        .append_rc_content(include_str!("dialogs.rc"))
        .compile()
        .expect("the resource compiler runs");
}
