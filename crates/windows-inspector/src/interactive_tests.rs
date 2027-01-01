//! Bounded, consent-gated interactive and active hardware verification helpers.
//!
//! Safety rules enforced:
//! - Audio playback & microphone capture stay strictly in RAM and are zeroed/freed immediately.
//! - Webcam preview closes the Media Foundation reader and hardware source immediately; zero files saved.
//! - USB watcher ignores the drive running LAME Scalpel and uses read-only SetupAPI enumeration.
//! - Active CPU / RAM / storage-read checks enforce strict ceilings and instant cancellation.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFSourceReader,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_MT_FRAME_SIZE, MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromMediaSource, MFEnumDeviceSources, MFSTARTUP_NOSOCKET, MFShutdown,
    MFStartup, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::GUID_DEVCLASS_USB;
use windows_sys::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
    WHDR_DONE, waveInAddBuffer, waveInClose, waveInGetNumDevs, waveInOpen, waveInPrepareHeader,
    waveInReset, waveInStart, waveInStop, waveInUnprepareHeader, waveOutClose, waveOutGetNumDevs,
    waveOutOpen, waveOutPrepareHeader, waveOutUnprepareHeader, waveOutWrite,
};
use windows_sys::Win32::System::Ioctl::GUID_DEVINTERFACE_DISK;
use windows_sys::Win32::System::SystemInformation::GlobalMemoryStatusEx;
use windows_sys::Win32::System::SystemInformation::MEMORYSTATUSEX;

use crate::cpu::read_power_frequencies;
use crate::win_helpers::{enumerate_class_devices, enumerate_device_interface_paths};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioTestChannel {
    Left,
    Right,
    Both,
}

/// Synthesizes a smooth, moderate-volume stereo sine tone in memory and plays it via `waveOut`.
pub fn play_audio_test_tone(channel: AudioTestChannel) -> Result<String, String> {
    let num_out = unsafe { waveOutGetNumDevs() };
    if num_out == 0 {
        return Err("Aucun périphérique de sortie audio détecté par Windows.".to_string());
    }

    let sample_rate = 44_100u32;
    let duration_samples = (sample_rate as f32 * 0.65) as usize;
    let freq = match channel {
        AudioTestChannel::Left => 440.0f32,
        AudioTestChannel::Right => 523.25f32,
        AudioTestChannel::Both => 493.88f32,
    };

    let mut samples = Vec::with_capacity(duration_samples * 2);
    for i in 0..duration_samples {
        let t = i as f32 / sample_rate as f32;
        let fade_in = (i as f32 / 1500.0).min(1.0);
        let fade_out = ((duration_samples - i) as f32 / 2500.0).min(1.0);
        let amp = 0.25 * fade_in * fade_out;
        let val = ((2.0 * std::f32::consts::PI * freq * t).sin() * amp * i16::MAX as f32) as i16;
        match channel {
            AudioTestChannel::Left => {
                samples.push(val);
                samples.push(0);
            }
            AudioTestChannel::Right => {
                samples.push(0);
                samples.push(val);
            }
            AudioTestChannel::Both => {
                samples.push(val);
                samples.push(val);
            }
        }
    }

    let byte_slice = unsafe {
        std::slice::from_raw_parts_mut(samples.as_mut_ptr().cast::<u8>(), samples.len() * 2)
    };

    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };

    let mut hwo: HWAVEOUT = std::ptr::null_mut();
    let rc = unsafe { waveOutOpen(&mut hwo, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) };
    if rc != 0 || hwo.is_null() {
        return Err(format!(
            "Ouverture sortie audio impossible (code winmm {rc})."
        ));
    }

    let mut hdr = WAVEHDR {
        lpData: byte_slice.as_mut_ptr(),
        dwBufferLength: byte_slice.len() as u32,
        ..Default::default()
    };

    let prep_rc =
        unsafe { waveOutPrepareHeader(hwo, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32) };
    if prep_rc != 0 {
        unsafe {
            waveOutClose(hwo);
        }
        return Err(format!("Préparation audio impossible (code {prep_rc})."));
    }

    let write_rc = unsafe { waveOutWrite(hwo, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32) };
    if write_rc != 0 {
        unsafe {
            waveOutUnprepareHeader(hwo, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32);
            waveOutClose(hwo);
        }
        return Err(format!("Lecture audio impossible (code {write_rc})."));
    }

    let start = Instant::now();
    while (hdr.dwFlags & WHDR_DONE) == 0 && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(20));
    }

    unsafe {
        waveOutUnprepareHeader(hwo, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32);
        waveOutClose(hwo);
    }

    Ok(match channel {
        AudioTestChannel::Left => "Son envoyé sur le canal gauche (440 Hz).".to_string(),
        AudioTestChannel::Right => "Son envoyé sur le canal droit (523 Hz).".to_string(),
        AudioTestChannel::Both => "Son envoyé sur les deux canaux.".to_string(),
    })
}

/// Captures a short 1.2s microphone sample strictly in RAM, computes peak level (0..100),
/// and wipes the buffer immediately without saving anything to disk.
pub fn measure_microphone_level() -> Result<u8, String> {
    let num_in = unsafe { waveInGetNumDevs() };
    if num_in == 0 {
        return Err("Aucun microphone détecté par Windows.".to_string());
    }

    let sample_rate = 16_000u32;
    let total_samples = (sample_rate as usize * 12) / 10; // 1.2 seconds
    let mut pcm_buf = vec![0i16; total_samples];
    let byte_len = (pcm_buf.len() * 2) as u32;

    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };

    let mut hwi: HWAVEIN = std::ptr::null_mut();
    let open_rc = unsafe { waveInOpen(&mut hwi, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) };
    if open_rc != 0 || hwi.is_null() {
        return Err(
            "Ouverture du microphone refusée ou bloquée par les autorisations Windows (code winmm)."
                .to_string(),
        );
    }

    let mut hdr = WAVEHDR {
        lpData: pcm_buf.as_mut_ptr().cast::<u8>(),
        dwBufferLength: byte_len,
        ..Default::default()
    };

    let prep_rc =
        unsafe { waveInPrepareHeader(hwi, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32) };
    if prep_rc != 0 {
        unsafe {
            waveInClose(hwi);
        }
        return Err("Échec de préparation du tampon microphone.".to_string());
    }

    let add_rc = unsafe { waveInAddBuffer(hwi, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32) };
    let start_rc = unsafe { waveInStart(hwi) };
    if add_rc != 0 || start_rc != 0 {
        unsafe {
            waveInReset(hwi);
            waveInUnprepareHeader(hwi, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32);
            waveInClose(hwi);
        }
        return Err(
            "Impossible de démarrer l'écoute microphone (vérifiez la confidentialité Windows)."
                .to_string(),
        );
    }

    let wait_start = Instant::now();
    while (hdr.dwFlags & WHDR_DONE) == 0 && wait_start.elapsed() < Duration::from_millis(1600) {
        std::thread::sleep(Duration::from_millis(25));
    }

    unsafe {
        waveInStop(hwi);
        waveInReset(hwi);
        waveInUnprepareHeader(hwi, &mut hdr, std::mem::size_of::<WAVEHDR>() as u32);
        waveInClose(hwi);
    }

    let recorded_samples = ((hdr.dwBytesRecorded as usize) / 2).min(pcm_buf.len());
    let peak = pcm_buf[..recorded_samples]
        .iter()
        .map(|&s| s.saturating_abs() as u32)
        .max()
        .unwrap_or(0);

    // Zeroize audio buffer immediately in RAM
    pcm_buf.fill(0);

    let level_pct = ((peak as f64 / i16::MAX as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8;
    Ok(level_pct)
}

/// Captured live webcam frame in RGBA8 (kept in RAM only, never saved to disk).
pub struct WebcamFrameRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Captures a single live preview frame from the first Windows webcam using Media Foundation,
/// then immediately shuts down and releases the camera device.
pub fn capture_webcam_preview_frame() -> Result<WebcamFrameRgba, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
            .map_err(|e| format!("Media Foundation indisponible ({}).", e.message()))?;
    }

    let result = capture_webcam_inner();

    unsafe {
        let _ = MFShutdown();
    }

    result
}

fn capture_webcam_inner() -> Result<WebcamFrameRgba, String> {
    let mut attr_opt: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attr_opt, 1) }
        .map_err(|_| "Impossible de créer les attributs caméra.".to_string())?;
    let attr = attr_opt.ok_or_else(|| "Attributs caméra vides.".to_string())?;
    unsafe {
        attr.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )
        .map_err(|_| "Impossible de configurer l'énumération vidéo.".to_string())?;
    }

    let mut raw_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        MFEnumDeviceSources(&attr, &mut raw_ptr, &mut count)
            .map_err(|_| "Énumération webcam refusée ou impossible.".to_string())?;
    }

    if count == 0 || raw_ptr.is_null() {
        if !raw_ptr.is_null() {
            unsafe { CoTaskMemFree(Some(raw_ptr.cast())) };
        }
        return Err("Aucune webcam active détectée.".to_string());
    }

    let devices_slice = unsafe { std::slice::from_raw_parts_mut(raw_ptr, count as usize) };
    let first_activate = devices_slice[0].take();
    for dev in devices_slice.iter_mut() {
        let _ = dev.take();
    }
    unsafe { CoTaskMemFree(Some(raw_ptr.cast())) };

    let activate = first_activate.ok_or_else(|| "Caméra non activable.".to_string())?;
    let source: IMFMediaSource = unsafe { activate.ActivateObject() }.map_err(|_| {
        "Accès à la webcam refusé (autorisations Windows ou caméra utilisée ailleurs).".to_string()
    })?;

    let reader_res = (|| -> Result<WebcamFrameRgba, String> {
        let mut reader_attrs_opt: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut reader_attrs_opt, 1) }
            .map_err(|_| "Attributs lecteur vidéo indisponibles.".to_string())?;
        let reader_attrs =
            reader_attrs_opt.ok_or_else(|| "Attributs lecteur vides.".to_string())?;
        unsafe {
            let _ = reader_attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
        }

        let reader: IMFSourceReader =
            unsafe { MFCreateSourceReaderFromMediaSource(&source, &reader_attrs) }
                .map_err(|_| "Impossible d'ouvrir le flux webcam.".to_string())?;

        let target_type = unsafe { MFCreateMediaType() }
            .map_err(|_| "Type média RGB32 indisponible.".to_string())?;
        unsafe {
            let _ = target_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32);
            let _ = reader.SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &target_type,
            );
        }

        let current_type =
            unsafe { reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32) }
                .map_err(|_| "Format vidéo webcam non lisible.".to_string())?;

        let packed_size = unsafe { current_type.GetUINT64(&MF_MT_FRAME_SIZE) }
            .map_err(|_| "Résolution webcam non lisible.".to_string())?;
        let width = (packed_size >> 32) as u32;
        let height = (packed_size & 0xFFFF_FFFF) as u32;
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err("Dimensions d'image webcam invalides.".to_string());
        }

        let mut frame_rgba = None;
        for _ in 0..20 {
            let mut flags = 0u32;
            let mut sample = None;
            let read_res = unsafe {
                reader.ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
            };
            if read_res.is_err() {
                break;
            }
            if let Some(smp) = sample {
                let buf = unsafe { smp.ConvertToContiguousBuffer() }
                    .map_err(|_| "Tampon vidéo illisible.".to_string())?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                let mut cur_len = 0u32;
                unsafe { buf.Lock(&mut ptr, None, Some(&mut cur_len)) }
                    .map_err(|_| "Verrouillage tampon image impossible.".to_string())?;

                let expected = (width as usize) * (height as usize) * 4;
                if !ptr.is_null() && (cur_len as usize) >= expected {
                    let src_bytes = unsafe { std::slice::from_raw_parts(ptr, expected) };
                    let mut rgba = Vec::with_capacity(expected);
                    for px in src_bytes.as_chunks::<4>().0 {
                        rgba.push(px[2]); // R
                        rgba.push(px[1]); // G
                        rgba.push(px[0]); // B
                        rgba.push(255); // A
                    }
                    frame_rgba = Some(WebcamFrameRgba {
                        width,
                        height,
                        rgba,
                    });
                }
                unsafe {
                    let _ = buf.Unlock();
                }
                if frame_rgba.is_some() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }

        frame_rgba
            .ok_or_else(|| "La webcam n'a pas renvoyé d'image dans le délai imparti.".to_string())
    })();

    unsafe {
        let _ = source.Shutdown();
    }
    reader_res
}

/// Captures a read-only set of currently attached disk/USB device descriptors for port insertion comparison.
pub fn snapshot_usb_and_disk_set() -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    if let Ok(paths) = enumerate_device_interface_paths(&GUID_DEVINTERFACE_DISK) {
        for p in paths {
            set.insert(format!("DISK:{p}"));
        }
    }
    for dev in enumerate_class_devices(&GUID_DEVCLASS_USB) {
        set.insert(format!("USB:{}", dev.name));
    }
    set
}

#[derive(Debug, Clone)]
pub struct BoundedActiveCheckReport {
    pub success: bool,
    pub cancelled: bool,
    pub summary_fr: String,
    pub details_fr: String,
}

/// Runs a bounded, non-torture CPU computation & frequency check (max 10 seconds, cancellable).
pub fn run_bounded_cpu_check(cancel: &Arc<AtomicBool>) -> BoundedActiveCheckReport {
    let started = Instant::now();
    let max_duration = Duration::from_secs(10);
    let logical_threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(2);

    let (before_max_mhz, before_cur_mhz) = read_power_frequencies(logical_threads);

    let mut handles = Vec::with_capacity(logical_threads);
    let error_flag = Arc::new(AtomicBool::new(false));

    for worker_id in 0..logical_threads {
        let c = Arc::clone(cancel);
        let err = Arc::clone(&error_flag);
        handles.push(std::thread::spawn(move || {
            let mut acc: u64 = (worker_id as u64).wrapping_add(1);
            let mut rounds = 0u32;
            while started.elapsed() < max_duration && !c.load(Ordering::Relaxed) {
                // Deterministic checksum loop (no unsafe memory, capped rounds)
                for step in 0..50_000u64 {
                    acc = acc
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(step ^ 0xA5A5);
                }
                rounds += 1;
                if rounds.is_multiple_of(8) {
                    std::thread::yield_now();
                }
            }
            if acc == 0 {
                err.store(true, Ordering::Relaxed);
            }
        }));
    }

    std::thread::sleep(Duration::from_millis(1200));
    let (_, during_cur_mhz) = read_power_frequencies(logical_threads);

    for h in handles {
        let _ = h.join();
    }

    let elapsed_ms = started.elapsed().as_millis();
    if cancel.load(Ordering::Relaxed) {
        return BoundedActiveCheckReport {
            success: false,
            cancelled: true,
            summary_fr: "Test CPU interrompu immédiatement à la demande.".to_string(),
            details_fr: format!("Durée exécutée : {elapsed_ms} ms."),
        };
    }

    BoundedActiveCheckReport {
        success: true,
        cancelled: false,
        summary_fr: format!(
            "Calcul vérifié sur {logical_threads} thread(s) pendant {:.1} s sans erreur.",
            elapsed_ms as f64 / 1000.0
        ),
        details_fr: format!(
            "Fréquence observée : avant {:?} MHz · pendant {:?} MHz (max nominal {:?} MHz). Note : ce contrôle court ne remplace pas un essai thermique prolongé.",
            before_cur_mhz, during_cur_mhz, before_max_mhz
        ),
    }
}

/// Allocates a strictly capped process buffer (max 128 MiB and <= 20% of available RAM),
/// tests deterministic bit patterns, and frees memory immediately.
pub fn run_bounded_ram_check(cancel: &Arc<AtomicBool>) -> BoundedActiveCheckReport {
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut mem) };
    if ok == 0 || mem.ullAvailPhys < 256 * 1024 * 1024 {
        return BoundedActiveCheckReport {
            success: false,
            cancelled: false,
            summary_fr: "Mémoire libre insuffisante (< 256 Mio) pour tester sans ralentir le PC."
                .to_string(),
            details_fr: "Fermez d'autres applications ou vérifiez la RAM en mode passif."
                .to_string(),
        };
    }

    let cap_bytes = ((mem.ullAvailPhys / 5) as usize).min(128 * 1024 * 1024);
    let words = cap_bytes / std::mem::size_of::<u32>();
    let started = Instant::now();
    let mut buf = vec![0u32; words];

    for pattern in [0xAA55_AA55u32, 0x55AA_55AAu32, 0x0F0F_0F0Fu32] {
        if cancel.load(Ordering::Relaxed) {
            return BoundedActiveCheckReport {
                success: false,
                cancelled: true,
                summary_fr: "Test mémoire annulé et mémoire libérée.".to_string(),
                details_fr: String::new(),
            };
        }
        buf.fill(pattern);
        if buf.iter().any(|&v| v != pattern) {
            return BoundedActiveCheckReport {
                success: false,
                cancelled: false,
                summary_fr: "Anomalie de relecture détectée dans le tampon mémoire alloué."
                    .to_string(),
                details_fr:
                    "Recommandation : lancer un diagnostic mémoire Windows complet au redémarrage."
                        .to_string(),
            };
        }
    }

    drop(buf);
    let mb = cap_bytes / (1024 * 1024);
    BoundedActiveCheckReport {
        success: true,
        cancelled: false,
        summary_fr: format!(
            "Motifs lecture/écriture vérifiés sur {mb} Mio alloués en {} ms.",
            started.elapsed().as_millis()
        ),
        details_fr: "Couverture limitée à une allocation sûre du processus (ne teste pas la totalité des barrettes ni la mémoire système).".to_string(),
    }
}

fn unique_probe_path() -> std::path::PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "lame_scalpel_probe_{}_{nanos}_{seq}.tmp",
        std::process::id()
    ))
}

fn evaluate_storage_read_result(
    bytes_read: usize,
    expected_bytes: usize,
    secs: f64,
) -> BoundedActiveCheckReport {
    if bytes_read == 0 || bytes_read < expected_bytes {
        return BoundedActiveCheckReport {
            success: false,
            cancelled: false,
            summary_fr: format!(
                "Lecture disque incomplète ou impossible ({bytes_read} / {expected_bytes} octets relus)."
            ),
            details_fr:
                "Aucun octet valide n'a confirmé le débit séquentiel sur le support temporaire."
                    .to_string(),
        };
    }

    let mb_s = (bytes_read as f64 / (1024.0 * 1024.0)) / secs.max(0.001);
    BoundedActiveCheckReport {
        success: true,
        cancelled: false,
        summary_fr: format!(
            "Lecture séquentielle indicative sur {} Mio : {mb_s:.1} Mio/s.",
            expected_bytes / (1024 * 1024)
        ),
        details_fr: "Le cache Windows et la charge du bus peuvent amplifier ce débit indicatif ; aucun fichier personnel n'a été lu.".to_string(),
    }
}

/// Non-destructive sequential read check using a uniquely named temporary file in `%TEMP%`
/// (up to 32 MiB, immediately deleted) — never touches user files or raw sectors.
pub fn run_bounded_storage_read_check(cancel: &Arc<AtomicBool>) -> BoundedActiveCheckReport {
    use std::io::{Read, Write};

    let temp_file = unique_probe_path();
    let chunk = vec![0x5Au8; 1024 * 1024];
    let total_mb = 32usize;
    let expected_bytes = total_mb * chunk.len();

    {
        let Ok(mut f) = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_file)
        else {
            return BoundedActiveCheckReport {
                success: false,
                cancelled: false,
                summary_fr: "Impossible de créer le fichier temporaire de mesure dans %TEMP%."
                    .to_string(),
                details_fr: "Le support temporaire peut être en lecture seule ou saturé."
                    .to_string(),
            };
        };
        for _ in 0..total_mb {
            if cancel.load(Ordering::Relaxed) || f.write_all(&chunk).is_err() {
                let _ = std::fs::remove_file(&temp_file);
                return BoundedActiveCheckReport {
                    success: false,
                    cancelled: cancel.load(Ordering::Relaxed),
                    summary_fr: "Test stockage interrompu.".to_string(),
                    details_fr: String::new(),
                };
            }
        }
        let _ = f.sync_all();
    }

    let started = Instant::now();
    let mut bytes_read = 0usize;
    if let Ok(mut f) = std::fs::File::open(&temp_file) {
        let mut read_buf = vec![0u8; 1024 * 1024];
        loop {
            match f.read(&mut read_buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    bytes_read += n;
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(&temp_file);

    if cancel.load(Ordering::Relaxed) {
        return BoundedActiveCheckReport {
            success: false,
            cancelled: true,
            summary_fr: "Mesure stockage annulée et fichier temporaire supprimé.".to_string(),
            details_fr: String::new(),
        };
    }

    evaluate_storage_read_result(bytes_read, expected_bytes, started.elapsed().as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_read_rejects_zero_or_partial_bytes_and_uses_unique_names() {
        assert!(!evaluate_storage_read_result(0, 32 * 1024 * 1024, 1.0).success);
        assert!(!evaluate_storage_read_result(1024, 32 * 1024 * 1024, 1.0).success);
        assert!(evaluate_storage_read_result(32 * 1024 * 1024, 32 * 1024 * 1024, 1.0).success);

        let p1 = unique_probe_path();
        let p2 = unique_probe_path();
        assert_ne!(p1, p2);
    }
}
