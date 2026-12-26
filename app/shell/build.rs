// Links the engine library. Build it first: `swift build -c release` in ../engine-apple.
// On Windows and Linux the engine is app/engine-mpv, an ordinary crate, and libmpv is loaded when the app starts.
// With the `stub-engine` feature there is nothing to link: src/stub.rs supplies the same functions.
fn main() {
    let for_mac = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "macos");
    if for_mac && std::env::var_os("CARGO_FEATURE_STUB_ENGINE").is_none() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine-apple/.build/release");
        let folder = folder.canonicalize().expect("build the engine first: swift build -c release in app/engine-apple");
        println!("cargo:rustc-link-search=native={}", folder.display());
        println!("cargo:rustc-link-lib=dylib=PlayerBridge");
        // `cargo run` finds the engine in its build folder. install.sh points the installed app at its own copy.
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", folder.display());
        println!("cargo:rerun-if-changed={}", folder.join("libPlayerBridge.dylib").display());
    }
    tauri_build::build()
}
