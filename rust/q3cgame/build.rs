// q3cgame and q3cgame-mp (which includes this file) are the same source;
// the package name picks cfg(missionpack), the C's MISSIONPACK. No C is
// left in either: the module is all Rust.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    if std::env::var("CARGO_PKG_NAME").unwrap() == "q3cgame-mp" {
        println!("cargo::rustc-cfg=missionpack");
    }
}
