//! WASAPI process loopback.
//!
//! The audio service makes the copy: this process never opens the game, and the
//! sounds of other programs, such as a voice chat or music, are not in it.
#![expect(unsafe_code, reason = "WASAPI is a COM API")]

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use openlogi_core::app::ProcessId;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{Interface, Ref, implement};

use crate::impact::{CHANNELS, SAMPLE_RATE};
use crate::{GameSoundError, Stop};

pub(crate) const SUPPORTED: bool = true;

/// `WAVE_FORMAT_IEEE_FLOAT`.
const FLOAT_FORMAT: u16 = 3;
const BYTES_PER_SAMPLE: u16 = 4;

/// 20 ms, in units of 100 ns.
const BUFFER: i64 = 200_000;

/// How soon a request to stop is noticed while the game is silent.
const WAIT_MS: u32 = 100;

const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(5);

#[expect(
    clippy::cast_possible_truncation,
    reason = "the structure has a few bytes"
)]
const PARAMS_BYTES: u32 = size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32;

/// COM on the listening thread, which nothing else uses.
struct Com;

impl Com {
    fn enter() -> windows::core::Result<Self> {
        // SAFETY: a plain call; `Drop` balances it on this thread, because the
        // value never leaves the function that creates it.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: balances the successful `CoInitializeEx` in `enter`. Every
        // interface is declared after this value, so it is released first.
        unsafe { CoUninitialize() };
    }
}

/// An auto-reset event the audio service sets when sound has arrived.
struct Event(HANDLE);

impl Event {
    fn new() -> windows::core::Result<Self> {
        // SAFETY: no attributes and no name are passed, so there is nothing to
        // keep alive.
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once. The audio
        // client that signals it is declared later, so it is released first.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The service reports the end of an activation through an object of ours.
mod activated {
    #![expect(
        clippy::inline_always,
        clippy::ref_as_ptr,
        reason = "both are in what `implement` generates"
    )]

    use super::{
        IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
        IActivateAudioInterfaceCompletionHandler_Impl, Ref, SyncSender, implement,
    };

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    pub(super) struct Activated(pub(super) SyncSender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
        fn ActivateCompleted(
            &self,
            _operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
        ) -> windows::core::Result<()> {
            let _ = self.0.try_send(());
            Ok(())
        }
    }
}

fn activate(process: ProcessId) -> Result<IAudioClient, GameSoundError> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: process.get(),
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Dropping a PROPVARIANT frees what it points to, and this one points to the
    // stack.
    let variant = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: PARAMS_BYTES,
                        pBlobData: (&raw mut params).cast::<u8>(),
                    },
                },
            }),
        },
    });
    let (sender, answer) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = activated::Activated(sender).into();
    // SAFETY: the device name is a static string, and `variant` and `params`
    // outlive the wait below. The service keeps its own reference to the handler.
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *variant),
            &handler,
        )
    }?;
    answer
        .recv_timeout(ACTIVATION_TIMEOUT)
        .map_err(|_| GameSoundError::NoAnswer)?;
    let mut result = windows::core::HRESULT(0);
    let mut interface = None;
    // SAFETY: both are live writable out-pointers, and the operation completed.
    unsafe { operation.GetActivateResult(&raw mut result, &raw mut interface) }?;
    result.ok()?;
    Ok(interface.ok_or(GameSoundError::NoAnswer)?.cast()?)
}

/// Hand over what `process` plays, as interleaved samples, until `stop`.
pub(crate) fn capture(
    process: ProcessId,
    stop: &Stop,
    mut on_samples: impl FnMut(&[f32]),
) -> Result<(), GameSoundError> {
    let _com = Com::enter()?;
    let arrived = Event::new()?;
    let client = activate(process)?;
    let frame_bytes = CHANNELS * BYTES_PER_SAMPLE;
    // The virtual device has no format of its own: the service converts.
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT_FORMAT,
        nChannels: CHANNELS,
        nSamplesPerSec: u32::from(SAMPLE_RATE),
        nAvgBytesPerSec: u32::from(SAMPLE_RATE) * u32::from(frame_bytes),
        nBlockAlign: frame_bytes,
        wBitsPerSample: BYTES_PER_SAMPLE * 8,
        cbSize: 0,
    };
    // SAFETY: `format` is only read during the call, and the event outlives the
    // client.
    let sound: IAudioCaptureClient = unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER,
            0,
            &raw const format,
            None,
        )?;
        client.SetEventHandle(arrived.0)?;
        let sound = client.GetService()?;
        client.Start()?;
        sound
    };
    while !stop.requested() {
        // SAFETY: the event handle is open.
        match unsafe { WaitForSingleObject(arrived.0, WAIT_MS) } {
            WAIT_OBJECT_0 => read(&sound, &mut on_samples)?,
            WAIT_TIMEOUT => {}
            _ => return Err(windows::core::Error::from_thread().into()),
        }
    }
    // SAFETY: the client is started.
    unsafe { client.Stop() }?;
    Ok(())
}

/// Hand over every packet that has arrived.
fn read(
    sound: &IAudioCaptureClient,
    on_samples: &mut impl FnMut(&[f32]),
) -> windows::core::Result<()> {
    // SAFETY: plain calls on a live interface.
    while unsafe { sound.GetNextPacketSize() }? > 0 {
        let mut data = std::ptr::null_mut::<u8>();
        let (mut frames, mut flags) = (0, 0);
        // SAFETY: three live writable out-pointers; the positions are not asked for.
        unsafe {
            sound.GetBuffer(&raw mut data, &raw mut frames, &raw mut flags, None, None)?;
        }
        let samples = usize::try_from(frames).unwrap_or(0) * usize::from(CHANNELS);
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0.cast_unsigned() != 0;
        if silent || data.is_null() {
            on_samples(&vec![0.0; samples]);
        } else {
            // SAFETY: the packet holds `frames` frames of `CHANNELS` floats, as
            // the client was initialized, and stays valid until `ReleaseBuffer`.
            // WASAPI aligns packets to `nBlockAlign`, a multiple of the float's.
            on_samples(unsafe {
                std::slice::from_raw_parts(data.cast::<c_void>().cast(), samples)
            });
        }
        // SAFETY: releases exactly the packet taken above, whose slice is gone.
        unsafe { sound.ReleaseBuffer(frames) }?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    use openlogi_core::app::ProcessId;
    use openlogi_core::config::GameHaptics;

    use crate::{Impact, listen};

    /// Five loud clicks, half a second apart, after one second of silence.
    fn clicks() -> Vec<u8> {
        let rate = 48_000_u32;
        let samples: Vec<i16> = (0..rate * 4)
            .map(|index| {
                let from_start = index.checked_sub(rate).map(|index| index % (rate / 2));
                let clicks_over = index >= rate + 5 * (rate / 2);
                match from_start {
                    Some(at) if at < 1_500 && !clicks_over => {
                        if index / 40 % 2 == 0 {
                            20_000
                        } else {
                            -20_000
                        }
                    }
                    _ => 0,
                }
            })
            .collect();
        let bytes = u32::try_from(samples.len() * 2).expect("a short file");
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(1_u16.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend(2_u16.to_le_bytes());
        wav.extend(16_u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        wav.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        wav
    }

    /// Plays sound through the default output, so it is run by hand:
    /// `cargo test -p openlogi-game-sound -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a sound output and plays through it"]
    fn clicks_of_one_program_are_felt_and_those_of_another_are_not() {
        let file = std::env::temp_dir().join("openlogi-game-sound-clicks.wav");
        fs::write(&file, clicks()).expect("the sound file is written");
        let play = |delay_ms: u16| {
            Command::new("powershell")
                .args(["-NoProfile", "-Command"])
                .arg(format!(
                    "Start-Sleep -Milliseconds {delay_ms}; \
                     (New-Object Media.SoundPlayer '{}').PlaySync()",
                    file.display()
                ))
                .spawn()
                .expect("PowerShell starts")
        };
        let mut game = play(3000);
        // Its clicks fall between the game's.
        let mut stranger = play(3250);
        let (sender, impacts) = channel();
        let start = Instant::now();
        let listener = listen(
            ProcessId::new(game.id()).expect("a process id"),
            GameHaptics::Balanced,
            move |impact| {
                let _ = sender.send((start.elapsed(), impact));
            },
        )
        .expect("listening starts");
        game.wait().expect("the sound ends");
        stranger.wait().expect("the sound ends");
        std::thread::sleep(Duration::from_millis(300));
        drop(listener);
        let heard: Vec<(Duration, Impact)> = impacts.iter().collect();
        println!("{heard:#?}");
        assert_eq!(heard.len(), 5, "{heard:?}");
        for pair in heard.windows(2) {
            let gap = pair[1].0.abs_diff(pair[0].0).as_millis();
            assert!((450..=550).contains(&gap), "{heard:?}");
        }
    }
}
