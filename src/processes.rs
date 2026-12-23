use super::*;
use std::collections::HashMap;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::ProcessStatus::*;
#[derive(Clone)]
pub struct Entry {
    pub pid: u32,
    pub name: String,
    pub memory: usize,
    pub cpu: f64,
    pub io: f64,
}
#[derive(Clone, Copy)]
struct Sample {
    cpu: u64,
    io: u64,
    when: Instant,
}
static PREVIOUS: OnceLock<Mutex<HashMap<u32, Sample>>> = OnceLock::new();
fn ticks(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}
pub fn scan() -> Vec<Entry> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut e = zeroed::<PROCESSENTRY32W>();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut out = Vec::new();
        let mut next = HashMap::new();
        let mut prev = PREVIOUS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap();
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1) as f64;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let mut memory = 0;
                let mut cpu = 0.0;
                let mut io = 0.0;
                let h = OpenProcess(
                    PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                    0,
                    e.th32ProcessID,
                );
                if !h.is_null() {
                    let mut m = zeroed::<PROCESS_MEMORY_COUNTERS>();
                    m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                    if GetProcessMemoryInfo(h, &mut m, m.cb) != 0 {
                        memory = m.WorkingSetSize;
                    }
                    let (mut create, mut exit, mut kernel, mut user) =
                        (zeroed(), zeroed(), zeroed(), zeroed());
                    let mut counters = zeroed::<IO_COUNTERS>();
                    let time_ok =
                        GetProcessTimes(h, &mut create, &mut exit, &mut kernel, &mut user) != 0;
                    let io_ok = GetProcessIoCounters(h, &mut counters) != 0;
                    if time_ok {
                        let now = Instant::now();
                        let c = ticks(kernel) + ticks(user);
                        let bytes = if io_ok {
                            counters
                                .ReadTransferCount
                                .saturating_add(counters.WriteTransferCount)
                        } else {
                            0
                        };
                        if let Some(old) = prev.get(&e.th32ProcessID) {
                            let seconds = now.duration_since(old.when).as_secs_f64();
                            if seconds > 0.05 {
                                cpu = (c.saturating_sub(old.cpu) as f64
                                    / 10_000_000.0
                                    / seconds
                                    / cores
                                    * 100.0)
                                    .clamp(0.0, 100.0);
                                io = bytes.saturating_sub(old.io) as f64 / seconds / 1_048_576.0;
                            }
                        }
                        next.insert(
                            e.th32ProcessID,
                            Sample {
                                cpu: c,
                                io: bytes,
                                when: now,
                            },
                        );
                    }
                    CloseHandle(h);
                }
                out.push(Entry {
                    pid: e.th32ProcessID,
                    name: from_wide(&e.szExeFile),
                    memory,
                    cpu,
                    io,
                });
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        *prev = next;
        CloseHandle(snap);
        out.sort_by_key(|e| e.name.to_lowercase());
        out
    }
}
#[link(name = "kernel32")]
extern "system" {
    fn IsProcessCritical(process: HANDLE, critical: *mut i32) -> i32;
}
pub fn end(pid: u32) {
    unsafe {
        if pid <= 4 || pid == std::process::id() {
            return;
        }
        let h = OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        );
        if !h.is_null() {
            let mut critical = 0;
            if IsProcessCritical(h, &mut critical) != 0 && critical == 0 {
                TerminateProcess(h, 1);
            }
            CloseHandle(h);
        }
    }
}
