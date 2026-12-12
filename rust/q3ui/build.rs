// bg_public.h's missionpack variants (rust/q3bg) are behind cfg(missionpack),
// which q3_ui never sets.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
}
