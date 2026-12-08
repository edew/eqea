// Builds the C of code/game that is not ported yet into the module, as
// CMakeLists.txt builds the native module (gnu90, -O2, signed char,
// wrapping signed overflow). Shared with q3game-mp, which includes this
// file: the package name picks MISSIONPACK.
//
// The list shrinks as files are ported; when it is empty no C is left.
const C_FILES: &[&str] = &[
    "ai_chat.c", "ai_cmd.c", "ai_dmnet.c", "ai_dmq3.c", "ai_main.c", "ai_team.c", "ai_vcmd.c",
];

fn main() {
    let mp = std::env::var("CARGO_PKG_NAME").unwrap() == "q3game-mp";
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    if mp {
        println!("cargo::rustc-cfg=missionpack");
    }
    println!("cargo::rustc-env=Q3GAME_DATE={}", build_date());
    println!("cargo::rerun-if-env-changed=SOURCE_DATE_EPOCH");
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
        .define("NDEBUG", None);
    if mp {
        b.define("MISSIONPACK", None);
    }
    for f in C_FILES {
        b.file(code.join(f));
    }
    println!("cargo::rerun-if-changed={}", code.display());
    b.compile(if mp { "qagame_c_mp" } else { "qagame_c" });
}

/// The date in the form of C's `__DATE__` ("Mmm dd yyyy", the day padded
/// with a space), for g_main's "gamedate": SOURCE_DATE_EPOCH when it is
/// set (as GCC does), else now, in UTC.
fn build_date() -> String {
    let secs: i64 = match std::env::var("SOURCE_DATE_EPOCH") {
        Ok(v) => v.trim().parse().expect("SOURCE_DATE_EPOCH"),
        Err(_) => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64,
    };
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {:>2} {}", MON[(m - 1) as usize], d, y)
}
