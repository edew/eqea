// The missionpack ui module: cfg(missionpack), the C's MISSIONPACK, for
// bg_public.h's and ui_shared.h's missionpack variants (rust/q3bg,
// rust/q3uishared). No C is left: the module is all Rust.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    // cfg(module = "<crate>"): which module crate is compiling the shared
    // source, for the names of its C-variadic entry points (unique per crate)
    println!("cargo::rustc-check-cfg=cfg(module, values(\"q3game\", \"q3game_mp\", \"q3cgame\", \"q3cgame_mp\", \"q3ui\", \"q3ui_mp\"))");
    println!("cargo::rustc-cfg=module=\"{}\"", std::env::var("CARGO_PKG_NAME").unwrap().replace('-', "_"));
    println!("cargo::rustc-cfg=missionpack");
}
