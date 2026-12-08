// Builds the C of code/q3_ui that is not ported yet into the module, as
// CMakeLists.txt builds the native module (gnu90, -O2, signed char,
// wrapping signed overflow).
//
// The list shrinks as files are ported; when it is empty no C is left.
const C_FILES: &[&str] = &[
    "ui_addbots.c", "ui_atoms.c", "ui_cdkey.c", "ui_cinematics.c", "ui_confirm.c", "ui_connect.c",
    "ui_controls2.c", "ui_credits.c", "ui_demo2.c", "ui_display.c", "ui_gameinfo.c", "ui_ingame.c",
    "ui_loadconfig.c", "ui_menu.c", "ui_mfield.c", "ui_mods.c", "ui_network.c", "ui_options.c",
    "ui_playermodel.c", "ui_players.c", "ui_playersettings.c", "ui_preferences.c", "ui_qmenu.c",
    "ui_removebots.c", "ui_saveconfig.c", "ui_serverinfo.c", "ui_servers2.c", "ui_setup.c", "ui_sound.c",
    "ui_sparena.c", "ui_specifyserver.c", "ui_splevel.c", "ui_sppostgame.c", "ui_spreset.c", "ui_spskill.c",
    "ui_startserver.c", "ui_team.c", "ui_teamorders.c", "ui_video.c",
];

fn main() {
    // bg_public.h's missionpack variants (rust/q3bg): never for q3_ui
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    if C_FILES.is_empty() {
        return;
    }
    let code = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code/q3_ui");
    let mut b = cc::Build::new();
    b.include(&code)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fcommon")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-w")
        .opt_level(2)
        .define("NDEBUG", None);
    for f in C_FILES {
        b.file(code.join(f));
    }
    println!("cargo::rerun-if-changed={}", code.display());
    println!("cargo::rerun-if-changed={}", code.join("../game").display());
    println!("cargo::rerun-if-changed={}", code.join("../cgame/tr_types.h").display());
    println!("cargo::rerun-if-changed={}", code.join("../ui/ui_public.h").display());
    b.compile("q3ui_c");
}
