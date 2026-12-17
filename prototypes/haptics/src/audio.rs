//! The controller's sound device: four channels, the last two driving the grip actuators.
//! Opened in one of four ways (`AudioMode`), so the latency test can compare them. It always
//! streams, silence included, so a burst never waits for the stream to start.

use crate::synth::{Haptics, RATE};
use crate::{AudioMode, AudioStatus, BurstMark, app};
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};
use wasapi::*;

const MS: f32 = 1.0e-4; // 100 ns units to ms

fn status(f: impl FnOnce(&mut AudioStatus)) {
    f(&mut app().audio.lock().unwrap());
}

struct Stream {
    client: AudioClient,
    render: AudioRenderClient,
    event: Option<Handle>,
    format: WaveFormat,
    /// Polling: frames to keep queued.
    target: u32,
    exclusive_events: bool,
}

/// The controller's playback device, matched by name. Also reports every device and the default.
fn find_device() -> Result<Device, String> {
    let e = DeviceEnumerator::new().map_err(|e| e.to_string())?;
    let default = e.get_default_device(Direction::Render).ok();
    let default_id = default.as_ref().and_then(|d| d.get_id().ok()).unwrap_or_default();
    let default_name = default.as_ref().and_then(|d| d.get_friendlyname().ok()).unwrap_or_default();
    let collection = e.get_device_collection(Direction::Render).map_err(|e| e.to_string())?;
    let mut names = vec![];
    let mut found = None;
    for dev in &collection {
        let Ok(dev) = dev else { continue };
        let name = dev.get_friendlyname().unwrap_or_default();
        names.push(name.clone());
        if found.is_none() && (name.contains("DualSense") || name.contains("Wireless Controller")) {
            found = Some(dev);
        }
    }
    let ds_id = found.as_ref().and_then(|d| d.get_id().ok()).unwrap_or_default();
    status(|s| {
        s.devices = names;
        s.default_device = default_name;
        s.controller_is_default = !ds_id.is_empty() && ds_id == default_id;
    });
    found.ok_or_else(|| "no DualSense sound device: is it plugged in by USB?".into())
}

/// Whether Windows' "Audio enhancements" run on the controller in shared mode, read from the
/// endpoint's `Disable_SysFx` property (1 means switched off). Read fresh each time, because the
/// player can change it while the app runs.
pub fn enhancements() -> String {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, PKEY_AudioEndpoint_Disable_SysFx};
    use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32;
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ};
    let id = match find_device().and_then(|d| d.get_id().map_err(|e| e.to_string())) {
        Ok(id) => id,
        Err(_) => return "unknown".into(),
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let read = || -> windows::core::Result<u32> {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let store = e.GetDevice(&windows::core::HSTRING::from(id.as_str()))?.OpenPropertyStore(STGM_READ)?;
            PropVariantToUInt32(&store.GetValue(&PKEY_AudioEndpoint_Disable_SysFx)?)
        };
        match read() {
            Ok(1) => "off".into(),
            Ok(_) => "on".into(),
            Err(e) => format!("unknown ({e})"),
        }
    }
}

fn describe(f: &WaveFormat) -> String {
    let kind = match f.get_subformat() {
        Ok(SampleType::Float) => "float",
        Ok(SampleType::Int) => "int",
        Err(_) => "?",
    };
    format!("{} channels, {} Hz, {}-bit {kind}, mask 0x{:X}", f.get_nchannels(), f.get_samplespersec(), f.get_bitspersample(), f.get_dwchannelmask())
}

fn open(mode: AudioMode, poll_periods: u32) -> Result<Stream, String> {
    let dev = find_device()?;
    let name = dev.get_friendlyname().unwrap_or_default();
    let mut client = dev.get_iaudioclient().map_err(|e| e.to_string())?;
    let mix = client.get_mixformat().map_err(|e| e.to_string())?;
    let (def, min) = client.get_device_period().map_err(|e| e.to_string())?;
    let fx = enhancements();
    status(|s| {
        s.device = name;
        s.mix = describe(&mix);
        s.mix_channels = mix.get_nchannels();
        s.enhancements = fx;
    });
    let e = |e: WasapiError| e.to_string();
    let mut exclusive_events = false;
    let mut target = 0;
    let format = match mode {
        AudioMode::Shared | AudioMode::LowLatency => {
            if mix.get_nchannels() < 4 {
                return Err(format!(
                    "Windows mixes the controller as {} channels, so shared mode can't reach the grip actuators. \
                     Set it to Quadraphonic (Sound settings, the controller, Configure), or try an exclusive mode.",
                    mix.get_nchannels()
                ));
            }
            if mode == AudioMode::Shared {
                client
                    .initialize_client(&mix, Direction::Render, StreamMode::EventsShared { autoconvert: false, buffer_duration_hns: def }, None)
                    .map_err(e)?;
            } else {
                let p = client.get_shared_mode_engine_period(&mix).map_err(e)?;
                let ms = |f: u32| f as f32 / mix.get_samplespersec() as f32 * 1000.0;
                status(|s| {
                    s.engine_periods = format!(
                        "default {:.2}, fundamental {:.2}, min {:.2}, max {:.2} ms",
                        ms(p.default),
                        ms(p.fundamental),
                        ms(p.min),
                        ms(p.max)
                    )
                });
                client.initialize_shared_audio_stream(&mix, TimingMode::Events, p.min).map_err(e)?;
            }
            mix
        }
        AudioMode::ExclusiveEvents | AudioMode::ExclusivePolling => {
            // The device's own format: 4 channels, 16-bit, 48 kHz (research for issue #3).
            let want = WaveFormat::new(16, 16, SampleType::Int, 48_000, 4, Some(0x33));
            let fmt = client.is_supported_exclusive_with_quirks(&want).map_err(|_| "the controller refused 4-channel 16-bit 48 kHz in exclusive mode".to_string())?;
            let period = client.calculate_aligned_period_near(min, None, &fmt).map_err(e)?;
            let stream_mode = |p: i64| match mode {
                AudioMode::ExclusiveEvents => StreamMode::EventsExclusive { period_hns: p },
                _ => StreamMode::PollingExclusive { period_hns: p, buffer_duration_hns: p * 8 },
            };
            if let Err(err) = client.initialize_client(&fmt, Direction::Render, stream_mode(period), None) {
                // A period the device can't align: ask it for the size it wants, and try once more.
                let size = client.get_buffer_size().map_err(|_| err.to_string())?;
                client = dev.get_iaudioclient().map_err(e)?;
                let aligned = calculate_period_100ns(size as i64, 48_000);
                client.initialize_client(&fmt, Direction::Render, stream_mode(aligned), None).map_err(e)?;
            }
            exclusive_events = mode == AudioMode::ExclusiveEvents;
            let period_frames = (min as f32 * MS / 1000.0 * RATE).ceil() as u32;
            target = period_frames * poll_periods.max(1);
            fmt
        }
    };
    let event = match mode {
        AudioMode::ExclusivePolling => None,
        _ => Some(client.set_get_eventhandle().map_err(e)?),
    };
    let render = client.get_audiorenderclient().map_err(e)?;
    let buffer = client.get_buffer_size().map_err(e)?;
    let latency = client.get_stream_latency().unwrap_or(0);
    let label = match mode {
        AudioMode::Shared => "shared",
        AudioMode::LowLatency => "low-latency shared (IAudioClient3)",
        AudioMode::ExclusiveEvents => "exclusive, event driven",
        AudioMode::ExclusivePolling => "exclusive, polling",
    };
    status(|s| {
        s.mode = label.into();
        s.format = describe(&format);
        s.period_ms = match mode {
            AudioMode::Shared => def as f32 * MS,
            AudioMode::LowLatency => 0.0,
            _ => min as f32 * MS,
        };
        s.buffer_ms = buffer as f32 / format.get_samplespersec() as f32 * 1000.0;
        s.stream_latency_ms = latency as f32 * MS;
        s.underruns = 0;
        s.error.clear();
    });
    if mode == AudioMode::LowLatency {
        if let Ok((_, frames)) = client.get_current_shared_mode_engine_period() {
            status(|s| s.period_ms = frames as f32 / format.get_samplespersec() as f32 * 1000.0);
        }
    }
    Ok(Stream { client, render, event, format, target, exclusive_events })
}

/// Turn left/right samples into the device's format: channels 3 and 4 carry them, 1 and 2 stay silent.
fn encode(f: &WaveFormat, frames: &[[f32; 2]], out: &mut Vec<u8>) {
    out.clear();
    let ch = f.get_nchannels() as usize;
    let float = matches!(f.get_subformat(), Ok(SampleType::Float));
    let bits = f.get_bitspersample();
    for fr in frames {
        for c in 0..ch {
            let v = match c {
                2 => fr[0],
                3 => fr[1],
                _ => 0.0,
            };
            match (float, bits) {
                (true, _) => out.extend_from_slice(&v.to_le_bytes()),
                (false, 16) => out.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes()),
                (false, 24) => out.extend_from_slice(&((v * 8_388_607.0) as i32).to_le_bytes()[..3]),
                (false, _) => out.extend_from_slice(&((v as f64 * 2_147_483_647.0) as i32).to_le_bytes()),
            }
        }
    }
}

pub fn audio_loop() {
    let _ = initialize_mta();
    crate::win::realtime_thread();
    let a = app();
    let mut synth = Haptics::default();
    let mut frames = vec![];
    let mut bytes = vec![];
    loop {
        let (mode, poll) = {
            let s = a.settings.lock().unwrap();
            (s.audio_mode, s.poll_periods)
        };
        let st = match open(mode, poll) {
            Ok(st) => st,
            Err(err) => {
                status(|s| {
                    s.running = false;
                    s.error = err;
                });
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        println!("audio: {}", a.audio.lock().unwrap().mode);
        let rate = st.format.get_samplespersec() as f32;
        // Prefill one buffer of silence, then start.
        let fill = st.client.get_available_space_in_frames().unwrap_or(0) as usize;
        frames.resize(fill, [0.0; 2]);
        frames.fill([0.0; 2]);
        encode(&st.format, &frames, &mut bytes);
        let _ = st.render.write_to_device(&bytes, None);
        if let Err(e) = st.client.start_stream() {
            status(|s| s.error = format!("couldn't start: {e}"));
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        status(|s| s.running = true);
        let started = Instant::now();
        loop {
            {
                let s = a.settings.lock().unwrap();
                if s.audio_mode != mode || s.poll_periods != poll {
                    break;
                }
            }
            match &st.event {
                Some(ev) => {
                    if ev.wait_for_event(1000).is_err() {
                        status(|s| s.error = "the sound device stopped asking for audio".into());
                        break;
                    }
                }
                None => std::thread::sleep(Duration::from_millis(1)),
            }
            let Ok(padding) = st.client.get_current_padding() else {
                status(|s| s.error = "the sound device went away".into());
                break;
            };
            let n = if st.event.is_none() {
                st.target.saturating_sub(padding)
            } else {
                st.client.get_available_space_in_frames().unwrap_or(0)
            } as usize;
            if n == 0 {
                continue;
            }
            // Ran dry: the device had nothing left to play. (Exclusive events double-buffer, so
            // padding there doesn't mean the same.)
            if padding == 0 && !st.exclusive_events && started.elapsed() > Duration::from_secs(1) {
                status(|s| s.underruns += 1);
            }
            let (scene, tuning) = (*a.scene.lock().unwrap(), a.settings.lock().unwrap().tuning);
            frames.resize(n, [0.0; 2]);
            synth.render(&scene, &tuning, &mut frames);
            if !a.haptics_on.load(SeqCst) {
                frames.fill([0.0; 2]);
            }
            encode(&st.format, &frames, &mut bytes);
            if let Err(e) = st.render.write_to_device(&bytes, None) {
                status(|s| s.error = format!("write failed: {e}"));
                break;
            }
            let queued_ms = padding as f32 / rate * 1000.0;
            if synth.burst_started_at.is_some() {
                *a.burst.lock().unwrap() = Some(BurstMark { count: scene.bursts, at: Instant::now(), queued_ms });
            }
            status(|s| s.queued_ms = queued_ms);
        }
        let _ = st.client.stop_stream();
        status(|s| s.running = false);
    }
}
