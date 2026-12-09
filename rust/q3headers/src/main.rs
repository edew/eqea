//! q3headers DIR [--all]: writes DIR/code, id's headers (with --all, every
//! file of upstream/code) with this fork's upstream-patches/ applied: the
//! code/ tree the gen-types scripts and the hand-run generators read. Run
//! from the repository or with `cargo run -p q3headers`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let Some(dir) = a.get(1) else {
        eprintln!("usage: q3headers DIR [--all]");
        std::process::exit(2);
    };
    let dir = std::path::Path::new(dir);
    let code = if a.get(2).is_some_and(|x| x == "--all") { q3headers::tree(dir, |_| true) } else { q3headers::headers(dir) };
    eprintln!("wrote {}", code.display());
}
