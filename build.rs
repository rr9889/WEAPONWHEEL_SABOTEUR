use std::{env, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=src/native.cpp");
    println!("cargo:rerun-if-changed=src/input.h");
    let out = env::var("OUT_DIR").unwrap();
    let vc=env::var("VCVARS32").unwrap_or_else(|_|r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars32.bat".into());
    let cmd = format!(
        r#"call "{vc}" >nul && cl /nologo /c /O2 /MT /W4 /std:c++17 /Fo"{out}\wheel.obj" src\native.cpp && lib /nologo /OUT:"{out}\wheel.lib" "{out}\wheel.obj""#
    );
    assert!(Command::new("cmd")
        .args(["/D", "/C"])
        .raw_arg(cmd)
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=wheel");
    for lib in ["dxguid", "gdi32", "user32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
use std::os::windows::process::CommandExt;
