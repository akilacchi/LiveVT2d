//! Nivel del micrófono predeterminado.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub struct Mic {
    peak: Arc<AtomicU32>,
    /// El micrófono se escucha mientras esto siga vivo.
    _stream: cpal::Stream,
}

impl Mic {
    pub fn open() -> Result<Mic, String> {
        let device = cpal::default_host().default_input_device().ok_or("no hay micrófono")?;
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let peak = Arc::new(AtomicU32::new(0));
        let shared = peak.clone();
        let failed = |e: cpal::StreamError| eprintln!("micrófono: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| store(&shared, data.iter().copied()),
                failed,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| store(&shared, data.iter().map(|&v| v as f32 / 32768.0)),
                failed,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _: &cpal::InputCallbackInfo| {
                    store(&shared, data.iter().map(|&v| (v as f32 - 32768.0) / 32768.0))
                },
                failed,
                None,
            ),
            other => return Err(format!("formato de audio no soportado: {other:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Mic { peak, _stream: stream })
    }

    /// Volumen más alto desde la última lectura (0..1).
    pub fn take_level(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }
}

/// Guarda la media cuadrática del bloque si supera la anterior.
fn store(peak: &AtomicU32, samples: impl Iterator<Item = f32>) {
    let (mut sum, mut n) = (0.0f32, 0u32);
    for s in samples {
        sum += s * s;
        n += 1;
    }
    if n > 0 {
        let rms = (sum / n as f32).sqrt();
        // Para valores positivos, el orden de los bits coincide con el numérico.
        peak.fetch_max(rms.to_bits(), Ordering::Relaxed);
    }
}
