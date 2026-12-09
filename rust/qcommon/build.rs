// __DATE__ for Com_Init's banner and the version cvar: "Mmm dd yyyy", the
// day padded with a space. (The engine's C structs are q3types'.)
fn main() {
    let date = std::process::Command::new("date")
        .env("LC_ALL", "C")
        .arg("+%b %e %Y")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim_end().to_string())
        .unwrap_or_else(|| "Jan  1 1970".to_string());
    println!("cargo:rustc-env=Q3_BUILD_DATE={date}");
}
