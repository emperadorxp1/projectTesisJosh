//! Prueba manual contra el hardware real (no captura audio, solo enumera).
//! Ejecutar con: cargo test --test system_audio -- --ignored --nocapture

#[cfg(windows)]
#[test]
#[ignore = "requiere dispositivos de audio reales"]
fn lists_real_devices_and_apps() {
    use meeting_copilot_lib::domain::ports::AudioBackend;
    use meeting_copilot_lib::infrastructure::audio::SystemAudioBackend;

    let b = SystemAudioBackend;
    let devices = b.list_devices().expect("enumerar dispositivos");
    for d in devices.inputs.iter().chain(&devices.outputs) {
        println!("{} {}", if d.is_default { "*" } else { " " }, d.name);
    }
    assert!(
        !devices.outputs.is_empty(),
        "debe haber al menos una salida"
    );
    assert!(devices.inputs.iter().filter(|d| d.is_default).count() <= 1);
    let def_in = b
        .default_device_id(true)
        .expect("predeterminado de entrada");
    assert_eq!(
        def_in,
        devices
            .inputs
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.id.clone())
    );
    for a in b.list_apps().expect("enumerar apps") {
        println!("app: {} (PID {}, activa: {})", a.name, a.pid, a.active);
    }
}
