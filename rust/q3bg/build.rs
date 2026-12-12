// q3bg and q3bg-mp (which includes this file) are the same source; the
// package name picks cfg(missionpack), the C's MISSIONPACK.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    if std::env::var("CARGO_PKG_NAME").unwrap() == "q3bg-mp" {
        println!("cargo::rustc-cfg=missionpack");
    }
}
