// Build script of q3game, shared with q3game-mp (which includes this
// file): the package name picks MISSIONPACK (cfg(missionpack)), and
// g_main's "gamedate" comes from Q3GAME_DATE. The module is all Rust: the
// last C of code/game (ai_*.c) went with the ai ports.

fn main() {
    let mp = std::env::var("CARGO_PKG_NAME").unwrap() == "q3game-mp";
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    // cfg(module = "<crate>"): which module crate is compiling the shared
    // source, for the names of its C-variadic entry points (unique per crate)
    println!("cargo::rustc-check-cfg=cfg(module, values(\"q3game\", \"q3game_mp\", \"q3cgame\", \"q3cgame_mp\", \"q3ui\", \"q3ui_mp\"))");
    println!("cargo::rustc-cfg=module=\"{}\"", std::env::var("CARGO_PKG_NAME").unwrap().replace('-', "_"));
    if mp {
        println!("cargo::rustc-cfg=missionpack");
    }
    println!("cargo::rustc-env=Q3GAME_DATE={}", build_date());
    println!("cargo::rerun-if-env-changed=SOURCE_DATE_EPOCH");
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
