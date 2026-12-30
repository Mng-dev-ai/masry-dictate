fn main() {
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set("ProductName", "Masry Dictate")
        .set("FileDescription", "Masry Dictate")
        .set_icon("icon.ico")
        .set_manifest_file("app.manifest")
        .compile()
        .expect("the resource compiler runs");
}
