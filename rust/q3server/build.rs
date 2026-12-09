// The game modules' globals in ranges of their own (q3platform's
// modules.ld; q3platform::modules resets them at VM_Create).
fn main() {
    let ld = concat!(env!("CARGO_MANIFEST_DIR"), "/../q3platform/modules.ld");
    println!("cargo::rustc-link-arg-bins=-Wl,-T,{ld}");
    println!("cargo::rerun-if-changed={ld}");
}
