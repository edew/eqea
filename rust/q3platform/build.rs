// unix_main.c's __DATE__ and __TIME__ for Sys_PrintBinVersion. (The
// engine's C structs are q3types'.)
fn main() {
    let now = |fmt: &str, dflt: &str| {
        std::process::Command::new("date")
            .env("LC_ALL", "C")
            .arg(fmt)
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim_end().to_string())
            .unwrap_or_else(|| dflt.to_string())
    };
    // "Mmm dd yyyy", the day padded with a space, and "hh:mm:ss"
    println!("cargo:rustc-env=Q3_BUILD_DATE={}", now("+%b %e %Y", "Jan  1 1970"));
    println!("cargo:rustc-env=Q3_BUILD_TIME={}", now("+%H:%M:%S", "00:00:00"));
}
