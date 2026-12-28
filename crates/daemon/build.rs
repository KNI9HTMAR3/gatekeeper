fn main() -> std::io::Result<()> {
    let icon = "../../assets/gatekeeper.ico";
    // For the notification area, on a dark and on a light taskbar.
    let (tray, tray_light) = ("../../assets/tray.ico", "../../assets/tray-light.ico");
    for file in [icon, tray, tray_light] {
        println!("cargo:rerun-if-changed={file}");
    }
    winresource::WindowsResource::new()
        .set_icon_with_id(icon, "1")
        // `tray.rs` loads these by their number.
        .set_icon_with_id(tray, "2")
        .set_icon_with_id(tray_light, "3")
        .set("ProductName", "Gatekeeper")
        .set("FileDescription", "Gatekeeper")
        .compile()
}
