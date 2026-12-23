use super::*;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
#[derive(Default)]
pub struct Metrics {
    last: Option<(u64, u64)>,
    pub cpu: u32,
    pub ram: u32,
    pub used: u64,
    pub total: u64,
    pub history: std::collections::VecDeque<(u32, u32)>,
}
fn ticks(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}
impl Metrics {
    pub fn sample(&mut self) {
        unsafe {
            let (mut idle, mut kernel, mut user) = (zeroed(), zeroed(), zeroed());
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let total = ticks(kernel) + ticks(user);
                let idle = ticks(idle);
                if let Some((old_idle, old_total)) = self.last {
                    let dt = total.saturating_sub(old_total);
                    let di = idle.saturating_sub(old_idle);
                    if dt > 0 {
                        self.cpu = ((dt.saturating_sub(di) * 100) / dt).min(100) as u32;
                    }
                }
                self.last = Some((idle, total));
            }
            let mut mem = zeroed::<MEMORYSTATUSEX>();
            mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut mem) != 0 {
                self.ram = mem.dwMemoryLoad;
                self.total = mem.ullTotalPhys;
                self.used = mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys);
            }
            self.history.push_back((self.cpu, self.ram));
            while self.history.len() > 60 {
                self.history.pop_front();
            }
        }
    }
}
pub fn graph(c: &mut Surface, b: R, values: impl Iterator<Item = u32>, col: u32) {
    c.round(b, 7, 0xe1e7f1);
    for i in 1..4 {
        c.fill(r(b.x + 4, b.y + b.h * i / 4, b.w - 8, 1), 0xcbd5e3);
    }
    let values: Vec<_> = values.collect();
    let step = (b.w - 8) as f32 / 59.0;
    for (i, v) in values.iter().enumerate() {
        let height = ((b.h - 8) * (*v as i32) / 100).max(1);
        let x = b.x + b.w - 4 - ((values.len() - i) as f32 * step).ceil() as i32;
        c.fill(
            r(x, b.y + b.h - 4 - height, step.ceil() as i32, height),
            col,
        );
    }
}
