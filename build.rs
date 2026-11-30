fn main() {
    let mut r = winres::WindowsResource::new();
    r.set_icon("assets/icon.ico");
    r.compile().unwrap();
}
