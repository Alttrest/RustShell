//! Windows Core Audio, bound to the current default playback endpoint.
use std::ptr::null;
use windows::{
    core::{Interface, Result},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{
            eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume,
            MMDeviceEnumerator,
        },
        System::Com::{
            CoCreateInstance, StructuredStorage::PropVariantToString, CLSCTX_ALL, STGM_READ,
        },
    },
};
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Audio {
    pub name: String,
    pub level: i32,
    pub muted: bool,
    pub available: bool,
}
unsafe fn endpoint() -> Result<(IMMDevice, IAudioEndpointVolume)> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
    Ok((dev, ep))
}
unsafe fn name(d: &IMMDevice) -> Result<String> {
    let prop = d
        .OpenPropertyStore(STGM_READ)?
        .GetValue(&PKEY_Device_FriendlyName)?;
    let mut s = [0; 512];
    PropVariantToString(&prop, &mut s)?;
    Ok(super::from_wide(&s))
}
pub fn read() -> Audio {
    unsafe {
        let Ok((dev, ep)) = endpoint() else {
            return Audio::default();
        };
        let (Ok(level), Ok(mute)) = (ep.GetMasterVolumeLevelScalar(), ep.GetMute()) else {
            return Audio::default();
        };
        Audio {
            name: name(&dev).unwrap_or_else(|_| "Ses çıkışı".into()),
            level: (level * 100.).round() as i32,
            muted: mute.as_bool(),
            available: true,
        }
    }
}
pub fn toggle() -> Result<()> {
    unsafe {
        let (_, ep) = endpoint()?;
        ep.SetMute(!ep.GetMute()?.as_bool(), null())
    }
}
pub fn set(level: i32) -> Result<()> {
    unsafe {
        let (_, ep) = endpoint()?;
        ep.SetMasterVolumeLevelScalar(level.clamp(0, 100) as f32 / 100., null())?;
        if level > 0 && ep.GetMute()?.as_bool() {
            ep.SetMute(false, null())?
        }
        Ok(())
    }
}
impl Audio {
    pub fn glyph(&self) -> &'static str {
        if !self.available || self.muted {
            return "\u{e74f}";
        }
        match self.level {
            0 => "\u{e992}",
            1..=33 => "\u{e993}",
            34..=66 => "\u{e994}",
            _ => "\u{e995}",
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_indicators() {
        let mut a = Audio {
            available: true,
            level: 40,
            ..Default::default()
        };
        assert_eq!(a.glyph(), "\u{e994}");
        a.muted = true;
        assert_eq!(a.glyph(), "\u{e74f}");
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub pid: u32,
    pub title: String,
    pub level: i32,
    pub muted: bool,
    pub active: bool,
}
pub fn sessions() -> Vec<Session> {
    unsafe {
        let Ok((dev, _)) = endpoint() else {
            return Vec::new();
        };
        let Ok(manager) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return Vec::new();
        };
        let Ok(list) = manager.GetSessionEnumerator() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in 0..list.GetCount().unwrap_or(0).min(256) {
            let Ok(base) = list.GetSession(i) else {
                continue;
            };
            let (Ok(control), Ok(volume)) = (
                base.cast::<IAudioSessionControl2>(),
                base.cast::<ISimpleAudioVolume>(),
            ) else {
                continue;
            };
            let pid = control.GetProcessId().unwrap_or(0);
            if pid == 0 {
                continue;
            }
            let level = (volume.GetMasterVolume().unwrap_or(0.0) * 100.0).round() as i32;
            let muted = volume.GetMute().unwrap_or_default().as_bool();
            let active = base.GetState().map(|s| s.0 == 1).unwrap_or(false);
            let path = super::icons::process_art(pid).0;
            let title = std::path::Path::new(&path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if title.is_empty() {
                continue;
            }
            if let Some(old) = out.iter_mut().find(|v: &&mut Session| v.pid == pid) {
                old.level = level;
                old.muted = muted;
                old.active |= active;
            } else {
                out.push(Session {
                    pid,
                    title,
                    level,
                    muted,
                    active,
                });
            }
        }
        out
    }
}
pub fn set_session(pid: u32, level: i32) -> Result<()> {
    unsafe {
        let (dev, _) = endpoint()?;
        let manager: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let base = list.GetSession(i)?;
            let control: IAudioSessionControl2 = base.cast()?;
            if control.GetProcessId()? == pid {
                let volume: ISimpleAudioVolume = base.cast()?;
                volume.SetMasterVolume(level.clamp(0, 100) as f32 / 100., null())?;
                if level > 0 {
                    volume.SetMute(false, null())?
                }
            }
        }
        Ok(())
    }
}

pub fn toggle_session(pid: u32) -> Result<()> {
    unsafe {
        let (dev, _) = endpoint()?;
        let manager: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let base = list.GetSession(i)?;
            let control: IAudioSessionControl2 = base.cast()?;
            if control.GetProcessId()? == pid {
                let volume: ISimpleAudioVolume = base.cast()?;
                volume.SetMute(!volume.GetMute()?.as_bool(), null())?;
            }
        }
        Ok(())
    }
}
pub fn poll_background() -> Option<(Audio, Vec<Session>)> {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    };
    static BUSY: AtomicBool = AtomicBool::new(false);
    static RESULT: OnceLock<Mutex<Option<(Audio, Vec<Session>)>>> = OnceLock::new();
    let result = RESULT.get_or_init(|| Mutex::new(None));
    let ready = result.lock().unwrap().take();
    if !BUSY.swap(true, Ordering::AcqRel) {
        std::thread::spawn(|| {
            let _com = super::Com::init();
            let sample = (read(), sessions());
            *RESULT.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(sample);
            BUSY.store(false, Ordering::Release);
        });
    }
    ready
}
