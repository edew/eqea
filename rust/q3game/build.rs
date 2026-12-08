// Builds the C of code/game that is not ported yet into the module, as
// CMakeLists.txt builds the native module (gnu90, -O2, signed char,
// wrapping signed overflow). Shared with q3game-mp, which includes this
// file: the package name picks MISSIONPACK.
//
// The list shrinks as files are ported; when it is empty no C is left.
const C_FILES: &[&str] = &[
    "ai_chat.c", "ai_cmd.c", "ai_dmnet.c", "ai_dmq3.c", "ai_main.c", "ai_team.c", "ai_vcmd.c",
    "bg_misc.c", "bg_pmove.c", "bg_slidemove.c",
    "g_active.c", "g_arenas.c", "g_bot.c", "g_client.c", "g_cmds.c", "g_combat.c", "g_items.c",
    "g_main.c", "g_mem.c", "g_misc.c", "g_missile.c", "g_mover.c", "g_session.c", "g_spawn.c",
    "g_svcmds.c", "g_target.c", "g_team.c", "g_trigger.c", "g_utils.c", "g_weapon.c",
];

fn main() {
    let mp = std::env::var("CARGO_PKG_NAME").unwrap() == "q3game-mp";
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    if mp {
        println!("cargo::rustc-cfg=missionpack");
    }
    if C_FILES.is_empty() {
        return;
    }
    let code = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code/game");
    let mut b = cc::Build::new();
    b.include(&code)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fcommon")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-w")
        .opt_level(2)
        .define("NDEBUG", None)
        // g_main.c's vmMain; the exported one is Rust's (transition.rs)
        .define("vmMain", "vmMain_c");
    if mp {
        b.define("MISSIONPACK", None);
    }
    for f in C_FILES {
        b.file(code.join(f));
    }
    println!("cargo::rerun-if-changed={}", code.display());
    b.compile(if mp { "qagame_c_mp" } else { "qagame_c" });
}
