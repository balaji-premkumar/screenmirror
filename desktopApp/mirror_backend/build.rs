//! Makes `cargo test` runnable on Windows.
//!
//! The note on `synchronization` in `src/lib.rs` explains the `vertdll.dll`
//! import that crashes a thread as soon as it parks. The linker looks for a
//! symbol from the place that first needs it onwards, so in a test program,
//! where std comes later, naming the right library early was not enough. Asking
//! for the symbols up front resolves them from that library in every target.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let is = |key: &str, value: &str| std::env::var(key).is_ok_and(|v| v == value);
    if is("CARGO_CFG_TARGET_OS", "windows") && is("CARGO_CFG_TARGET_ENV", "msvc") {
        for symbol in ["WaitOnAddress", "WakeByAddressSingle", "WakeByAddressAll"] {
            println!("cargo:rustc-link-arg=/INCLUDE:__imp_{symbol}");
        }
    }
}
