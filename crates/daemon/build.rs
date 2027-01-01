fn main() -> std::io::Result<()> {
    let icon = "../../assets/betterlink.ico";
    let tray = "../../assets/tray.ico";
    for file in [icon, tray] {
        println!("cargo:rerun-if-changed={file}");
    }
    winresource::WindowsResource::new()
        .set_icon_with_id(icon, "1")
        // `tray.rs` loads it by its number.
        .set_icon_with_id(tray, "2")
        .set("ProductName", "Betterlink")
        .set("FileDescription", "Betterlink")
        .compile()
}
