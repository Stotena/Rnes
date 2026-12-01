// Embeds assets/rnes.ico as the default application icon in the PE
// executable so Explorer shows the Rnes icon on the .exe and shortcuts.
fn main() {
    winresource::WindowsResource::new()
        .set_icon("assets/rnes.ico")
        .compile()
        .expect("failed to embed Windows application icon");
}
