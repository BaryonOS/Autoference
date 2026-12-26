fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // Cargo applies package-specific overrides even within the same profile.
    let level = std::env::var("OPT_LEVEL").expect("Cargo provides OPT_LEVEL");
    println!("cargo::rustc-env=AUTOFERENCE_CORE_OPT_LEVEL={level}");
}
