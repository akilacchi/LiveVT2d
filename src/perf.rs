//! Recursos que usa el propio programa (no el sistema): procesador y memoria.
//! Sin librerías: en Windows con las funciones del sistema, en Linux con /proc.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Usage {
    /// Porcentaje del total de procesadores del equipo.
    pub cpu: f32,
    /// Memoria en uso, en megabytes.
    pub memory_mb: f32,
}

/// Tiempo de procesador gastado y memoria actual de este proceso.
fn read() -> Option<(Duration, f32)> {
    imp::read()
}

/// Mide el uso entre dos llamadas.
pub struct Sampler {
    last: Option<(Duration, Instant)>,
    cores: f32,
    pub usage: Usage,
}

impl Default for Sampler {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        Sampler { last: None, cores, usage: Usage::default() }
    }
}

impl Sampler {
    /// Actualiza la medida si ya pasó al menos un segundo desde la anterior.
    pub fn update(&mut self) -> Usage {
        let now = Instant::now();
        if self.last.is_some_and(|(_, t)| now.duration_since(t) < Duration::from_millis(1000)) {
            return self.usage;
        }
        if let Some((cpu_time, memory)) = read() {
            if let Some((before, t)) = self.last {
                let wall = now.duration_since(t).as_secs_f32().max(1e-3);
                let used = cpu_time.saturating_sub(before).as_secs_f32();
                self.usage.cpu = (used / wall / self.cores * 100.0).clamp(0.0, 100.0);
            }
            self.usage.memory_mb = memory;
            self.last = Some((cpu_time, now));
        }
        self.usage
    }
}

/// Ticks de procesador (usuario + sistema) del texto de /proc/<pid>/stat.
pub fn parse_stat_ticks(stat: &str) -> Option<u64> {
    // El nombre va entre paréntesis y puede tener espacios.
    let rest = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // Tras el nombre: estado(0) ... utime(11) stime(12).
    Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
}

#[cfg(windows)]
mod imp {
    use super::Duration;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MemoryCounters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_non_paged: usize,
        quota_non_paged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(process: isize, created: *mut FileTime, exited: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut MemoryCounters, size: u32) -> i32;
    }

    fn ticks(t: FileTime) -> u64 {
        (t.high as u64) << 32 | t.low as u64
    }

    pub fn read() -> Option<(Duration, f32)> {
        // SAFETY: llamadas al sistema con estructuras propias del tamaño que esperan.
        unsafe {
            let process = GetCurrentProcess();
            let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
            if GetProcessTimes(process, &mut c, &mut e, &mut k, &mut u) == 0 {
                return None;
            }
            let mut m = MemoryCounters { cb: std::mem::size_of::<MemoryCounters>() as u32, ..Default::default() };
            if K32GetProcessMemoryInfo(process, &mut m, m.cb) == 0 {
                return None;
            }
            // Unidades de 100 nanosegundos.
            let time = Duration::from_nanos((ticks(k) + ticks(u)) * 100);
            Some((time, m.working_set as f32 / (1024.0 * 1024.0)))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{parse_stat_ticks, Duration};

    pub fn read() -> Option<(Duration, f32)> {
        let ticks = parse_stat_ticks(&std::fs::read_to_string("/proc/self/stat").ok()?)?;
        let pages: f32 = std::fs::read_to_string("/proc/self/statm").ok()?.split_whitespace().nth(1)?.parse().ok()?;
        Some((Duration::from_secs_f64(ticks as f64 / 100.0), pages * 4096.0 / (1024.0 * 1024.0)))
    }
}
