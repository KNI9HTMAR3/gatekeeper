fn main() -> std::io::Result<()> {
    let icon = "../../assets/gatekeeper.ico";
    println!("cargo:rerun-if-changed={icon}");
    // Resource id 1 is also what the tray icon loads.
    winresource::WindowsResource::new()
        .set_icon_with_id(icon, "1")
        .set("ProductName", "Gatekeeper")
        .set("FileDescription", "Gatekeeper")
        .compile()
}
