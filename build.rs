use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
fn resource_compiler() -> Option<PathBuf> {
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let p = dir.join("rc.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut dirs: Vec<_> = fs::read_dir(bin)
        .ok()?
        .flatten()
        .map(|d| d.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    dirs.sort();
    dirs.pop()
}
fn main() {
    println!("cargo:rerun-if-changed=assets/rustshell.ico");
    // rc.exe comes with the Windows SDK, as MSVC does. The GNU toolchain builds without an icon.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets/rustshell.ico");
    let rc = out.join("rustshell.rc");
    let res = out.join("rustshell.res");
    let escaped = icon.to_string_lossy().replace('\\', "\\\\");
    fs::write(&rc, format!("1 ICON \"{escaped}\"\n")).unwrap();
    let compiler = resource_compiler().expect("Windows SDK resource compiler (rc.exe) is required");
    let status = Command::new(compiler)
        .arg("/nologo")
        .arg(format!("/fo{}", res.display()))
        .arg(rc)
        .status()
        .unwrap();
    assert!(status.success(), "Could not compile RustShell icon");
    println!("cargo:rustc-link-arg={}", res.display());
}
