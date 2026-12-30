fn main() {
    // Without this Windows refuses to start the editor on a computer that has
    // no Vulkan driver, although only offline transcripts use it.
    let on = |k: &str| std::env::var_os(k).is_some();
    if on("CARGO_CFG_WINDOWS") && on("CARGO_FEATURE_VULKAN") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:vulkan-1.dll");
        println!("cargo:rustc-link-lib=delayimp");
    }
    tauri_build::build()
}
