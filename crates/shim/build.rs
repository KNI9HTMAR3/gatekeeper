fn main() -> std::io::Result<()> {
    let icon = "../../assets/gatekeeper.ico";
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
        .set_icon_with_id(icon, "1")
        .set("ProductName", "Gatekeeper")
        .set("FileDescription", "Gatekeeper")
        .compile()
}
