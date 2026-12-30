//! Gives the program a name that macOS can read in it. macOS keeps what it made ready
//! for the graphics chip in a folder of that name, the only one the sandbox lets the
//! program write in (`crates/inbox/src/speech.rs`). Without it every message would take
//! eight seconds longer.

fn main() {
    println!("cargo::rerun-if-changed=Info.plist");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let info = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("Info.plist");
        println!("cargo::rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}", info.display());
    }
}
