//! Adaptadores de audio: WASAPI (loopback de salida y por proceso, enumeración) y cpal (micrófono).

#[cfg(test)]
pub mod fake;

#[cfg(windows)]
mod cpal_mic;
#[cfg(windows)]
mod wasapi_loopback;
#[cfg(windows)]
pub use system::SystemAudioBackend;

use std::collections::HashMap;

/// Proceso raíz de una app: sube por los padres mientras tengan el mismo ejecutable
/// (p. ej. el servicio de audio de Chrome → el proceso principal de Chrome).
pub fn resolve_root_pid(pid: u32, processes: &HashMap<u32, (String, Option<u32>)>) -> u32 {
    let Some((name, _)) = processes.get(&pid) else {
        return pid;
    };
    let mut current = pid;
    // Límite defensivo ante ciclos por reutilización de PIDs.
    for _ in 0..32 {
        match processes.get(&current).and_then(|(_, parent)| *parent) {
            Some(parent)
                if parent != current && processes.get(&parent).is_some_and(|(n, _)| n == name) =>
            {
                current = parent;
            }
            _ => break,
        }
    }
    current
}

/// Nombre visible a partir del ejecutable: sin `.exe` y con la primera letra en mayúscula.
pub fn display_name(exe: &str) -> String {
    let base = exe
        .strip_suffix(".exe")
        .or_else(|| exe.strip_suffix(".EXE"))
        .unwrap_or(exe);
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(windows)]
mod system {
    use std::collections::{BTreeMap, HashMap};

    use sysinfo::{ProcessesToUpdate, System};
    use wasapi::{DeviceEnumerator, Direction, SessionState, initialize_mta};

    use super::{cpal_mic, display_name, resolve_root_pid, wasapi_loopback};
    use crate::audio::queue::SampleProducer;
    use crate::domain::audio::{AudioApp, AudioDevices, DeviceInfo, SourceSpec};
    use crate::domain::ports::{ActiveCapture, AudioBackend};
    use crate::error::{AppError, AppResult};

    pub struct SystemAudioBackend;

    fn err(context: &str, e: impl std::fmt::Display) -> AppError {
        AppError::Internal(format!("{context}: {e}"))
    }

    /// Ejecuta `f` en un hilo con COM en modo MTA (el hilo principal de Tauri es STA).
    fn with_com<T: Send + 'static>(
        f: impl FnOnce() -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        std::thread::spawn(move || {
            initialize_mta()
                .ok()
                .map_err(|e| err("no se pudo inicializar COM", e))?;
            f()
        })
        .join()
        .map_err(|_| AppError::Internal("el hilo de audio entró en pánico".into()))?
    }

    fn list(enumerator: &DeviceEnumerator, dir: Direction) -> AppResult<Vec<DeviceInfo>> {
        let default_id = enumerator
            .get_default_device(dir)
            .and_then(|d| d.get_id())
            .ok();
        let collection = enumerator
            .get_device_collection(dir)
            .map_err(|e| err("dispositivos", e))?;
        let mut out = Vec::new();
        for i in 0..collection
            .get_nbr_devices()
            .map_err(|e| err("dispositivos", e))?
        {
            let Ok(dev) = collection.get_device_at_index(i) else {
                continue;
            };
            let Ok(id) = dev.get_id() else { continue };
            let name = dev
                .get_friendlyname()
                .unwrap_or_else(|_| "Dispositivo sin nombre".into());
            out.push(DeviceInfo {
                is_default: Some(&id) == default_id.as_ref(),
                id,
                name,
            });
        }
        Ok(out)
    }

    impl AudioBackend for SystemAudioBackend {
        fn list_devices(&self) -> AppResult<AudioDevices> {
            with_com(|| {
                let e = DeviceEnumerator::new().map_err(|e| err("enumerador WASAPI", e))?;
                Ok(AudioDevices {
                    inputs: list(&e, Direction::Capture)?,
                    outputs: list(&e, Direction::Render)?,
                })
            })
        }

        fn list_apps(&self) -> AppResult<Vec<AudioApp>> {
            // 1) PIDs con sesión de audio en cualquier salida activa.
            let sessions: Vec<(u32, bool)> = with_com(|| {
                let e = DeviceEnumerator::new().map_err(|e| err("enumerador WASAPI", e))?;
                let collection = e
                    .get_device_collection(Direction::Render)
                    .map_err(|e| err("salidas", e))?;
                let mut out = Vec::new();
                for i in 0..collection
                    .get_nbr_devices()
                    .map_err(|e| err("salidas", e))?
                {
                    let Ok(dev) = collection.get_device_at_index(i) else {
                        continue;
                    };
                    let Ok(manager) = dev.get_iaudiosessionmanager() else {
                        continue;
                    };
                    let Ok(sessions) = manager.get_audiosessionenumerator() else {
                        continue;
                    };
                    for j in 0..sessions.get_count().unwrap_or(0) {
                        let Ok(control) = sessions.get_session(j) else {
                            continue;
                        };
                        let Ok(pid) = control.get_process_id() else {
                            continue;
                        };
                        let state = control.get_state().unwrap_or(SessionState::Expired);
                        if pid != 0 && state != SessionState::Expired {
                            out.push((pid, state == SessionState::Active));
                        }
                    }
                }
                Ok(out)
            })?;

            // 2) Resolver el proceso raíz de cada app y agrupar.
            let mut sys =
                System::new().map_err(|e| err("no se pudo leer la lista de procesos", e))?;
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let procs: HashMap<u32, (String, Option<u32>)> = sys
                .processes()
                .iter()
                .map(|(pid, p)| {
                    (
                        pid.as_u32(),
                        (
                            p.name().to_string_lossy().into_owned(),
                            p.parent().map(|pp| pp.as_u32()),
                        ),
                    )
                })
                .collect();
            let own = std::process::id();
            let mut apps: BTreeMap<u32, AudioApp> = BTreeMap::new();
            for (pid, active) in sessions {
                let root = resolve_root_pid(pid, &procs);
                if root == own || resolve_root_pid(own, &procs) == root {
                    continue;
                }
                let name = procs
                    .get(&root)
                    .map(|(n, _)| display_name(n))
                    .unwrap_or_else(|| format!("PID {root}"));
                apps.entry(root)
                    .and_modify(|a| a.active |= active)
                    .or_insert(AudioApp {
                        pid: root,
                        name,
                        active,
                    });
            }
            let mut out: Vec<AudioApp> = apps.into_values().collect();
            out.sort_by(|a, b| {
                b.active
                    .cmp(&a.active)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            Ok(out)
        }

        fn default_device_id(&self, input: bool) -> AppResult<Option<String>> {
            with_com(move || {
                let e = DeviceEnumerator::new().map_err(|e| err("enumerador WASAPI", e))?;
                let dir = if input {
                    Direction::Capture
                } else {
                    Direction::Render
                };
                Ok(e.get_default_device(dir).and_then(|d| d.get_id()).ok())
            })
        }

        fn open(
            &self,
            spec: &SourceSpec,
            producer: SampleProducer,
        ) -> AppResult<Box<dyn ActiveCapture>> {
            Ok(match spec {
                SourceSpec::Mic { device_id } => {
                    Box::new(cpal_mic::start(device_id.clone(), producer)?)
                }
                SourceSpec::Loopback { device_id } => Box::new(wasapi_loopback::start(
                    wasapi_loopback::LoopbackTarget::Device(device_id.clone()),
                    producer,
                )?),
                SourceSpec::Process { pid } => Box::new(wasapi_loopback::start(
                    wasapi_loopback::LoopbackTarget::Process(*pid),
                    producer,
                )?),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn procs(list: &[(u32, &str, Option<u32>)]) -> HashMap<u32, (String, Option<u32>)> {
        list.iter()
            .map(|(p, n, parent)| (*p, (n.to_string(), *parent)))
            .collect()
    }

    #[test]
    fn climbs_to_root_with_same_exe() {
        let p = procs(&[
            (1, "explorer.exe", None),
            (10, "chrome.exe", Some(1)),
            (20, "chrome.exe", Some(10)),
            (30, "chrome.exe", Some(20)),
        ]);
        assert_eq!(resolve_root_pid(30, &p), 10);
        assert_eq!(resolve_root_pid(10, &p), 10);
    }

    #[test]
    fn unknown_or_cyclic_processes_are_safe() {
        assert_eq!(resolve_root_pid(99, &HashMap::new()), 99);
        let p = procs(&[(5, "a.exe", Some(6)), (6, "a.exe", Some(5))]);
        let r = resolve_root_pid(5, &p);
        assert!(r == 5 || r == 6);
    }

    #[test]
    fn display_names() {
        assert_eq!(display_name("Zoom.exe"), "Zoom");
        assert_eq!(display_name("chrome.exe"), "Chrome");
        assert_eq!(display_name("x"), "X");
        assert_eq!(display_name(""), "");
    }
}
