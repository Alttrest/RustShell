#![windows_subsystem = "windows"]
use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{exit, Command},
};
const PAYLOAD: &[u8] = include_bytes!(env!("RUSTSHELL_PAYLOAD"));
const BRAND: &[u8] = include_bytes!("rustfiles-brand.png");
const GALLERY: &[u8] = include_bytes!("rustfiles-gallery.png");
const SCRIPT: &str = include_str!("setup.ps1");
const RUSTFILES_MANIFEST: &str = include_str!("rustfiles-assets.json");
fn main() {
    let result = run();
    exit(if result.is_ok() { 0 } else { 1 });
}
fn run() -> std::io::Result<()> {
    let exe = env::current_exe()?;
    let args: Vec<_> = env::args_os().collect();
    let validation = args
        .windows(2)
        .find(|a| a[0] == "--verify-install")
        .map(|a| a[1].clone());
    let uninstall = exe
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("uninstall.exe"))
        || env::args().any(|a| a == "--uninstall");
    let temp: PathBuf = env::temp_dir().join(format!(
        "RustShellSetup-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    ));
    fs::create_dir_all(&temp)?;
    let script = temp.join("setup.ps1");
    let payload = temp.join("RustShell.exe");
    let outcome = (|| -> std::io::Result<()> {
        // Windows PowerShell 5.1 reads UTF-8 scripts reliably with a BOM.
        fs::write(temp.join("gallery.png"), GALLERY)?;
        fs::write(temp.join("brand.png"), BRAND)?;
        fs::write(&script, format!("\u{feff}{SCRIPT}"))?;
        fs::write(temp.join("rustfiles-assets.json"), RUSTFILES_MANIFEST)?;
        if !uninstall {
            fs::write(&payload, PAYLOAD)?;
        }
        let powershell =
            PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut cmd = Command::new(powershell);
        cmd.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script)
        .arg("-Payload")
        .arg(&payload)
        .arg("-Installer")
        .arg(&exe)
        .arg("-ParentId")
        .arg(std::process::id().to_string());
        cmd.arg("-ArkeDirectory").arg(&temp);
        if let Some(root) = validation {
            cmd.arg("-ValidationRoot").arg(root);
        }
        if uninstall {
            cmd.arg("-Uninstall");
        }
        cmd.creation_flags(0x08000000);
        let status = cmd.status()?;
        if !status.success() {
            return Err(std::io::Error::other("Setup failed"));
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp);
    outcome
}
