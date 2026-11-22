use std::io::Cursor;
use std::sync::mpsc::{channel, Sender};
use std::thread;
use tracing::{error, info, warn};

const MAX_ACTIVE_SINKS: usize = 8;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum SoundType {
    Warning,
    Finish,
}

#[derive(Clone)]
pub struct AudioService {
    sender: Option<Sender<SoundType>>,
}

impl AudioService {
    pub fn new() -> Self {
        let (tx, rx) = channel::<SoundType>();

        let spawned = thread::Builder::new()
            .name("arena-audio-worker".into())
            .spawn(move || {
                let mut output: Option<(rodio::OutputStream, rodio::OutputStreamHandle)> =
                    match rodio::OutputStream::try_default() {
                        Ok(res) => {
                            info!("Arena Native Audio Service initialized successfully");
                            Some(res)
                        }
                        Err(e) => {
                            warn!(
                                "Output audio OS belum tersedia saat startup (akan dicoba ulang saat putar suara): {}",
                                e
                            );
                            None
                        }
                    };

                let mut active_sinks: Vec<rodio::Sink> = Vec::new();

                while let Ok(sound) = rx.recv() {
                    active_sinks.retain(|s| !s.empty());

                    // Lazily initialize audio output if missing (e.g. HDMI/speaker plugged in after launch)
                    if output.is_none() {
                        match rodio::OutputStream::try_default() {
                            Ok(res) => {
                                info!("Arena Native Audio Service re-initialized");
                                output = Some(res);
                            }
                            Err(e) => {
                                warn!("Perangkat audio belum tersedia: {}", e);
                                continue;
                            }
                        }
                    }

                    let bytes: &'static [u8] = match sound {
                        SoundType::Warning => include_bytes!("../resources/sound/warning.mp3"),
                        SoundType::Finish => include_bytes!("../resources/sound/finish.mp3"),
                    };

                    let decode = || rodio::Decoder::new(Cursor::new(bytes));
                    let source = match decode() {
                        Ok(s) => s,
                        Err(e) => {
                            error!("Gagal decode audio file: {}", e);
                            continue;
                        }
                    };

                    // Try creating a sink on the current stream; if it fails (device changed/unplugged),
                    // drop the stale stream, re-initialize default output once, and retry.
                    let sink_res = output
                        .as_ref()
                        .map(|(_, h)| rodio::Sink::try_new(h));

                    let sink = match sink_res {
                        Some(Ok(s)) => Some(s),
                        _ => {
                            active_sinks.clear();
                            output = None;
                            match rodio::OutputStream::try_default() {
                                Ok(new_out) => {
                                    let s = rodio::Sink::try_new(&new_out.1).ok();
                                    output = Some(new_out);
                                    s
                                }
                                Err(e) => {
                                    error!("Gagal re-inisialisasi audio output: {}", e);
                                    None
                                }
                            }
                        }
                    };

                    if let Some(sink) = sink {
                        while active_sinks.len() >= MAX_ACTIVE_SINKS {
                            if let Some(oldest) = active_sinks.first() {
                                oldest.stop();
                            }
                            active_sinks.remove(0);
                        }
                        sink.append(source);
                        active_sinks.push(sink);
                        info!("Playing sound: {:?}", sound);
                    }
                }
            });

        match spawned {
            Ok(_) => Self { sender: Some(tx) },
            Err(e) => {
                error!("Gagal membuat audio worker thread: {}", e);
                Self { sender: None }
            }
        }
    }

    pub fn play(&self, sound: SoundType) -> Result<(), String> {
        let Some(sender) = &self.sender else {
            return Err("Layanan audio tidak tersedia".to_string());
        };
        sender
            .send(sound)
            .map_err(|e| format!("Audio channel error: {}", e))
    }
}
