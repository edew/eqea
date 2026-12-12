// The missionpack ui module: cfg(missionpack), the C's MISSIONPACK, for
// bg_public.h's and ui_shared.h's missionpack variants (rust/q3bg,
// rust/q3uishared). No C is left: the module is all Rust.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    println!("cargo::rustc-cfg=missionpack");
}
