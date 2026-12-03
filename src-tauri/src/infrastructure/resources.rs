//! Uso de CPU y memoria del propio proceso, para la QA de sesiones largas (SPEC §9).

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceSample {
    /// CPU del proceso en % del equipo completo (0–100).
    pub cpu_pct: f32,
    /// Memoria residente en MiB.
    pub rss_mib: f64,
}

pub struct ProcessMonitor {
    sys: System,
    pid: Pid,
    cores: f32,
}

impl ProcessMonitor {
    pub fn new() -> Option<Self> {
        let pid = sysinfo::get_current_pid().ok()?;
        let sys = System::new().ok()?;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let mut m = Self { sys, pid, cores };
        // La CPU se calcula por diferencia: la primera lectura solo sirve de referencia.
        m.refresh();
        Some(m)
    }

    fn refresh(&mut self) {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[self.pid]),
            false,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
    }

    /// Lectura desde la anterior.
    pub fn sample(&mut self) -> Option<ResourceSample> {
        self.refresh();
        let p = self.sys.process(self.pid)?;
        Some(ResourceSample {
            cpu_pct: p.cpu_usage() / self.cores,
            rss_mib: p.memory() as f64 / (1024.0 * 1024.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_the_current_process() {
        let mut m = ProcessMonitor::new().expect("monitor");
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let s = m.sample().expect("muestra");
        assert!(s.rss_mib > 1.0, "{s:?}");
        assert!((0.0..=100.0).contains(&s.cpu_pct), "{s:?}");
    }
}
