//! The page engine's stack. The interpreter recurses as NetLogo's procedures do; the app gives
//! each workspace 512 MB (`logos-native-bridge`'s `workspace.rs`), while WebAssembly's default
//! is 1 MB, which a recursive model overflows. A page's memory is reserved, not used, until the
//! model needs it.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg=-zstack-size={}", 256 << 20);
    }
}
