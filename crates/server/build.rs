fn main() {
    // `static_files!("web")` embeds every file in static/web, but Cargo only notices changes to
    // files that existed at the last build. Rebuild whenever anything under static/ changes, so a
    // new Trunk build (with new hashed file names) is always picked up.
    println!("cargo::rerun-if-changed=static");
}
