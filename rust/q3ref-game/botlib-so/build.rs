fn main() {
    cc::Build::new().file("src/engine.c").flag("-w").compile("lockstep_botlib_engine");
    println!("cargo:rerun-if-changed=src/engine.c");
}
