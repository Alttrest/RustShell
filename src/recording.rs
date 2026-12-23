use super::*;
use std::os::windows::process::CommandExt;
use std::sync::atomic::AtomicBool;
static RECORDING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
pub fn active() -> bool {
    RECORDING.load(Ordering::Acquire)
}
pub fn stop() {
    STOP.store(true, Ordering::Release);
}
pub fn start(seconds: u64) {
    if RECORDING.swap(true, Ordering::AcqRel) {
        return;
    }
    STOP.store(false, Ordering::Release);
    std::thread::spawn(move || {
        let result = (|| -> Option<PathBuf> {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let dir = PathBuf::from(std::env::var_os("USERPROFILE")?)
                .join("Videos")
                .join("RustShell");
            std::fs::create_dir_all(&dir).ok()?;
            let path = dir.join(format!(
                "Recording_{}.mp4",
                chrono::Local::now().format("%Y%m%d_%H%M%S")
            ));
            let mut child = Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "gdigrab",
                    "-framerate",
                    "30",
                    "-i",
                    "desktop",
                    "-vf",
                    "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "ultrafast",
                    "-pix_fmt",
                    "yuv420p",
                    "-y",
                ])
                .arg(&path)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .ok()?;
            let start = Instant::now();
            loop {
                if let Ok(Some(status)) = child.try_wait() {
                    if !status.success() {
                        return None;
                    }
                    break;
                }
                if STOP.load(Ordering::Acquire)
                    || (seconds > 0 && start.elapsed() >= Duration::from_secs(seconds))
                {
                    if let Some(mut input) = child.stdin.take() {
                        let _ = input.write_all(b"q\n");
                    }
                    if !child.wait().ok()?.success() {
                        return None;
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if path.metadata().ok()?.len() > 0 {
                Some(path)
            } else {
                None
            }
        })();
        RECORDING.store(false, Ordering::Release);
        if let Some(path) = result {
            let preview = path.with_extension("preview.png");
            let _ = std::process::Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
                .arg(&path)
                .args(["-frames:v", "1", "-vf", "scale=192:-1"])
                .arg(&preview)
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            let thumb = snipping::thumbnail(&preview);
            let _ = std::fs::remove_file(&preview);
            *SAVED_SNIP.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some((path, thumb));
            unsafe {
                PostMessageW(
                    BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                    WM_APP + 23,
                    0,
                    0,
                );
            }
        } else {
            unsafe {
                PostMessageW(
                    BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                    WM_APP + 27,
                    0,
                    0,
                );
            }
        }
    });
}
