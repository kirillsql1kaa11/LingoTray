fn main() {
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.rc");
    if std::env::var("TARGET").unwrap().ends_with("gnullvm") {
        let obj = format!("{}/icon.o", std::env::var("OUT_DIR").unwrap());
        assert!(std::process::Command::new("windres")
            .args(["app.rc", "-O", "coff", "-o", &obj])
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-arg={obj}");
        println!("cargo:rustc-link-arg=-static");
    }
}
