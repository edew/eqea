//! Smoke test of the C-against-Rust harness: start both renderers
//! (GetRefAPI, BeginRegistration = R_Init: cvars, GL state, the built-in
//! images, the shader scripts of the paks), register 2D shaders, draw a
//! frame of 2D (SetColor, DrawStretchPic), shut down with the window.
//! The GL call logs, prints and return values must be equal.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;

#[test]
fn init_2d_shutdown() {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };

    let white = r.register_shader("white");
    let console = r.register_shader_nomip("console");
    let chars = r.register_shader("gfx/2d/bigchars");
    let missing = r.register_shader("no/such/shader");
    assert!(white > 0);

    r.frame("2d frame", |re| unsafe {
        re.SetColor.unwrap()([1.0f32, 0.5, 0.25, 1.0].as_ptr());
        re.DrawStretchPic.unwrap()(0.0, 0.0, 640.0, 480.0, 0.0, 0.0, 1.0, 1.0, console);
        re.SetColor.unwrap()(std::ptr::null());
        re.DrawStretchPic.unwrap()(10.0, 20.0, 16.0, 16.0, 0.0625, 0.25, 0.125, 0.3125, chars);
        re.DrawStretchPic.unwrap()(100.5, 200.25, 33.0, 17.0, 0.0, 0.0, 1.0, 1.0, white);
        re.DrawStretchPic.unwrap()(5.0, 5.0, 50.0, 50.0, 0.0, 0.0, 1.0, 1.0, missing);
    });

    r.shutdown(true);
    eprintln!("compare_init: {} log lines equal", r.lines.get());
}
