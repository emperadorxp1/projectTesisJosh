//! Captura de micrófono con `cpal`.
//!
//! El callback solo convierte a f32 en un búfer preasignado y copia a la cola acotada.

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::StreamFormat;
use crate::queue::SampleProducer;

/// Abre el micrófono (predeterminado o por índice) y empieza a capturar.
/// El `Stream` devuelto debe mantenerse vivo; al soltarlo se detiene y libera el dispositivo.
pub fn start_mic(
    index: Option<usize>,
    producer: SampleProducer,
) -> Result<(cpal::Stream, StreamFormat)> {
    let host = cpal::default_host();
    let device = match index {
        Some(i) => host
            .input_devices()?
            .nth(i)
            .with_context(|| format!("no existe el dispositivo de entrada {i}"))?,
        None => host
            .default_input_device()
            .context("no hay micrófono predeterminado")?,
    };
    let name = device
        .description()
        .map(|d| d.to_string())
        .unwrap_or_else(|_| "?".into());
    let supported = device.default_input_config()?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();

    let format = StreamFormat {
        sample_rate: config.sample_rate,
        channels: config.channels,
        description: format!(
            "micrófono «{name}» ({} Hz, {} canales, {sample_format})",
            config.sample_rate, config.channels
        ),
    };

    let stream = match sample_format {
        SampleFormat::F32 => build::<f32>(&device, &config, producer)?,
        SampleFormat::I16 => build::<i16>(&device, &config, producer)?,
        SampleFormat::I32 => build::<i32>(&device, &config, producer)?,
        SampleFormat::U16 => build::<u16>(&device, &config, producer)?,
        other => return Err(anyhow!("formato de muestra no soportado: {other}")),
    };
    stream.play()?;
    Ok((stream, format))
}

fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut producer: SampleProducer,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    // 1 s de margen: el callback no debería reservar memoria.
    let mut scratch: Vec<f32> =
        Vec::with_capacity(config.sample_rate as usize * config.channels as usize);
    let stream = device.build_input_stream(
        *config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            scratch.clear();
            scratch.extend(data.iter().map(|&s| s.to_sample::<f32>()));
            producer.push_slice(&scratch);
        },
        |err| eprintln!("error en el stream del micrófono: {err}"),
        None,
    )?;
    Ok(stream)
}

/// Lista los dispositivos de entrada vistos por cpal.
pub fn print_devices() -> Result<()> {
    let host = cpal::default_host();
    println!("cpal ({:?}) — Entrada:", host.id());
    let default_id = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string());
    for (i, dev) in host.input_devices()?.enumerate() {
        let name = dev
            .description()
            .map(|d| d.to_string())
            .unwrap_or_else(|_| "?".into());
        let is_default = dev.id().ok().map(|id| id.to_string()) == default_id;
        let cfg = dev
            .default_input_config()
            .map(|c| {
                format!(
                    "{} Hz, {} can., {}",
                    c.sample_rate(),
                    c.channels(),
                    c.sample_format()
                )
            })
            .unwrap_or_else(|e| format!("sin config: {e}"));
        println!(
            "  [{i}] {name}{} — {cfg}",
            if is_default { " (predeterminado)" } else { "" }
        );
    }
    Ok(())
}
