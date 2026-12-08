//! The oracle alone, through the support code and the pak files: start
//! the C renderer, load q3dm1, render a view from a spawn point and a 2D
//! frame, shut down; twice, and the two logs must be equal (the recording
//! is deterministic) and not empty.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use q3ref_renderer as o;
use std::ffi::{c_char, c_int, c_uint, c_void};

type Fn0 = Option<unsafe extern "C" fn()>;

/// tr_public.h's refexport_t (the functions this test calls typed)
#[repr(C)]
struct RefExport {
    shutdown: Option<unsafe extern "C" fn(c_uint)>,
    begin_registration: Option<unsafe extern "C" fn(*mut u8)>,
    register_model: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    register_skin: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    register_shader: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    register_shader_nomip: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    load_world: Option<unsafe extern "C" fn(*const c_char)>,
    set_world_vis_data: Fn0,
    end_registration: Fn0,
    clear_scene: Fn0,
    add_ref_entity_to_scene: Fn0,
    add_poly_to_scene: Fn0,
    light_for_point: Fn0,
    add_light_to_scene: Option<unsafe extern "C" fn(*const f32, f32, f32, f32, f32)>,
    add_additive_light_to_scene: Fn0,
    render_scene: Option<unsafe extern "C" fn(*const RefDef)>,
    set_color: Option<unsafe extern "C" fn(*const f32)>,
    draw_stretch_pic: Option<unsafe extern "C" fn(f32, f32, f32, f32, f32, f32, f32, f32, c_int)>,
    draw_stretch_raw: Fn0,
    upload_cinematic: Fn0,
    begin_frame: Option<unsafe extern "C" fn(c_int)>,
    end_frame: Option<unsafe extern "C" fn(*mut c_int, *mut c_int)>,
    mark_fragments: Fn0,
    lerp_tag: Fn0,
    model_bounds: Fn0,
    register_font: Fn0,
    remap_shader: Fn0,
    get_entity_token: Fn0,
    in_pvs: Fn0,
}

/// tr_types.h's refdef_t
#[repr(C)]
struct RefDef {
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    fov_x: f32,
    fov_y: f32,
    vieworg: [f32; 3],
    viewaxis: [[f32; 3]; 3],
    time: c_int,
    rdflags: c_int,
    areamask: [u8; 32],
    text: [[c_char; 32]; 8],
}

fn layout(name: &str) -> usize {
    o::layout().into_iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("{name}")).1
}

fn run(origin: [f32; 3], yaw: f32) -> String {
    unsafe {
        o::test_side_reset(o::SIDE_C);
        o::test_gl_default();
        std::ptr::write_bytes(std::ptr::addr_of_mut!(o::ref_glConfig) as *mut u8, 0, layout("sizeof glconfig_t"));
        std::ptr::write_bytes(std::ptr::addr_of_mut!(o::ref_glState) as *mut u8, 0, layout("sizeof glstate_t"));
        o::rec_side = o::SIDE_C;
        let re = o::ref_GetRefAPI(8, std::ptr::addr_of_mut!(o::test_import) as *mut c_void) as *const RefExport;
        assert!(!re.is_null());
        let re = &*re;
        let mut cfg = vec![0u8; layout("sizeof glconfig_t")];
        let mut ok = !o::guard(|| re.begin_registration.unwrap()(cfg.as_mut_ptr()));
        let mut white = 0;
        ok &= !o::guard(|| white = re.register_shader.unwrap()(c"white".as_ptr()));
        ok &= !o::guard(|| re.load_world.unwrap()(c"maps/q3dm1.bsp".as_ptr()));
        assert!(ok, "{}", o::error_message());
        let mut fd: RefDef = std::mem::zeroed();
        fd.width = 640;
        fd.height = 480;
        fd.fov_x = 90.0;
        fd.fov_y = 73.739_8;
        fd.vieworg = [origin[0], origin[1], origin[2] + 26.0];
        q3shared::q_math::AnglesToAxis([0.0, yaw, 0.0].as_ptr(), fd.viewaxis.as_mut_ptr());
        fd.time = 1000;
        let frame = o::guard(|| {
            re.begin_frame.unwrap()(0);
            re.clear_scene.unwrap()();
            re.add_light_to_scene.unwrap()([origin[0] + 50.0, origin[1], origin[2] + 30.0].as_ptr(), 200.0, 1.0, 0.5, 0.25);
            re.render_scene.unwrap()(&fd);
            re.set_color.unwrap()([1.0f32, 1.0, 1.0, 0.5].as_ptr());
            re.draw_stretch_pic.unwrap()(0.0, 0.0, 64.0, 64.0, 0.0, 0.0, 1.0, 1.0, white);
            let (mut a, mut b) = (0, 0);
            re.end_frame.unwrap()(&mut a, &mut b);
        });
        assert!(!frame, "{}", o::error_message());
        assert!(!o::guard(|| re.shutdown.unwrap()(1)), "{}", o::error_message());
        o::take_log(o::SIDE_C)
    }
}

#[test]
fn layouts() {
    let l = o::layout();
    assert!(l.len() > 40);
    assert_eq!(layout("sizeof refdef_t"), std::mem::size_of::<RefDef>());
    assert_eq!(layout("sizeof refexport_t"), std::mem::size_of::<RefExport>());
}

#[test]
fn oracle_q3dm1_deterministic() {
    unsafe { o::test_init() };
    if !o::pak::install() {
        return;
    }
    let spawns = o::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch");
    assert!(!spawns.is_empty(), "no spawn points in q3dm1");
    let (origin, yaw) = spawns[0];
    let t = std::time::Instant::now();
    let a = run(origin, yaw);
    let t1 = t.elapsed();
    let b = run(origin, yaw);
    assert!(a.len() > 1000, "log too short:\n{a}");
    assert!(a.contains("DrawElements"), "no draw calls");
    assert!(a == b, "two runs gave different logs");
    let frame = a.split("Begin").count();
    eprintln!(
        "oracle q3dm1: log {} bytes, {} lines, {} DrawElements, run {:?}, hunk peak {} bytes",
        a.len(),
        a.lines().count(),
        a.matches("DrawElements").count(),
        t1,
        unsafe { o::test_hunk_peak[1] }
    );
    let _ = frame;
    if std::env::var_os("ORACLE_LOG").is_some() {
        std::fs::write(std::env::var("ORACLE_LOG").unwrap(), &a).unwrap();
    }
}
