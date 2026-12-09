// q3cgame and q3cgame-mp (which includes this file) are the same source;
// the package name picks cfg(missionpack), the C's MISSIONPACK. No C is
// left in either: the module is all Rust.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    // cfg(module = "<crate>"): which module crate is compiling the shared
    // source, for the names of its C-variadic entry points (unique per crate)
    println!("cargo::rustc-check-cfg=cfg(module, values(\"q3game\", \"q3game_mp\", \"q3cgame\", \"q3cgame_mp\", \"q3ui\", \"q3ui_mp\"))");
    println!("cargo::rustc-cfg=module=\"{}\"", std::env::var("CARGO_PKG_NAME").unwrap().replace('-', "_"));
    if std::env::var("CARGO_PKG_NAME").unwrap() == "q3cgame-mp" {
        println!("cargo::rustc-cfg=missionpack");
    }
}
