fn main() -> std::io::Result<()> {
    let icon = "../../assets/betterlink.ico";
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
        .set_icon_with_id(icon, "1")
        .set("ProductName", "Betterlink")
        .set("FileDescription", "Betterlink")
        .compile()
}
