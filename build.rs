fn main() {
    println!("cargo:rerun-if-changed=sova.ico");
    println!("cargo:rerun-if-changed=app.rc");
    let out = format!("{}/icon.o", std::env::var("OUT_DIR").unwrap());
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        assert!(std::process::Command::new("windres")
            .args(["app.rc", "-O", "coff", "-o", &out])
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-arg={out}");
    }
}
