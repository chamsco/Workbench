//! Windows gives the main thread 1 MB of stack. GPUI lays out the whole window on it, and an
//! unoptimised build of the thread view needs more, so the app asks for 8 MB as macOS gives.
//! On Windows it also embeds the pufferfish (installer/windows/cauldron.ico) as the exe's icon,
//! resource 1, which GPUI loads for the window and the taskbar.
fn main() {
    println!("cargo:rerun-if-changed=../../installer/windows/cauldron.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("../../installer/windows/cauldron.ico", "1");
        // What Task Manager and the file's properties call it (the package is "backspace").
        res.set("FileDescription", "Cauldron").set("ProductName", "Cauldron");
        res.compile().expect("embed the app icon");
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
}
