use windows_sys::Win32::Networking::WinInet::InternetGetConnectedState;
use std::sync::atomic::{AtomicBool,Ordering};
static ONLINE:AtomicBool=AtomicBool::new(false);
pub fn refresh()->bool{
    let mut flags=0;
    let online=unsafe{InternetGetConnectedState(&mut flags,0)!=0};
    ONLINE.swap(online,Ordering::Relaxed)!=online
}
pub fn online()->bool{ONLINE.load(Ordering::Relaxed)}
pub fn glyph()->&'static str{if online(){"\u{e774}"}else{"\u{e968}"}}
