// bg_public.h's missionpack variants (rust/q3bg) are behind cfg(missionpack),
// which q3_ui never sets.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    // cfg(module = "<crate>"): which module crate is compiling the shared
    // source, for the names of its C-variadic entry points (unique per crate)
    println!("cargo::rustc-check-cfg=cfg(module, values(\"q3game\", \"q3game_mp\", \"q3cgame\", \"q3cgame_mp\", \"q3ui\", \"q3ui_mp\"))");
    println!("cargo::rustc-cfg=module=\"{}\"", std::env::var("CARGO_PKG_NAME").unwrap().replace('-', "_"));
}
