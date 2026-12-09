// Compile the GLSL shaders to SPIR-V with glslc.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let glslc = std::env::var("GLSLC").unwrap_or_else(|_| "glslc".into());
    for name in ["fixed.vert", "fixed.frag", "gamma.vert", "gamma.frag"] {
        let src = PathBuf::from("shaders").join(name);
        println!("cargo:rerun-if-changed={}", src.display());
        let dst = out.join(format!("{name}.spv"));
        let status = Command::new(&glslc)
            .args(["-O", "--target-env=vulkan1.1", "-o"])
            .arg(&dst)
            .arg(&src)
            .status()
            .unwrap_or_else(|e| panic!("running {glslc}: {e}"));
        assert!(status.success(), "glslc failed on {name}");
    }
    println!("cargo:rerun-if-env-changed=GLSLC");
}
