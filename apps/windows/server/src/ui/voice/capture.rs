//! Win32 `winmm` 16kHz 单声道 16-bit PCM 麦克风录音采集器（零额外 crate 依赖）。

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_MAPPER: u32 = u32::MAX;
const CALLBACK_NULL: u32 = 0;
const WHDR_DONE: u32 = 0x0000_0001;
const MMSYSERR_NOERROR: u32 = 0;

pub(super) const SAMPLE_RATE: u32 = 16_000;
const CHUNK_SAMPLES: usize = 1_600; // 100 ms
const NUM_BUFFERS: usize = 4;

#[repr(C)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WaveHdr {
    data: *mut u8,
    buffer_length: u32,
    bytes_recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut WaveHdr,
    reserved: usize,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveInOpen(
        phwi: *mut *mut c_void,
        device_id: u32,
        pwfx: *const WaveFormatEx,
        callback: usize,
        instance: usize,
        flags: u32,
    ) -> u32;
    fn waveInPrepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInUnprepareHeader(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInAddBuffer(hwi: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveInStart(hwi: *mut c_void) -> u32;
    fn waveInReset(hwi: *mut c_void) -> u32;
    fn waveInClose(hwi: *mut c_void) -> u32;
}

/// 在当前线程持续采集 16kHz 单声道归一化 `f32` PCM，每凑齐一块音频即回调 `on_chunk` 实现流式送入，
/// 直到 `running` 置 `false` 或满 60 秒。
pub(super) fn record_streaming(
    running: Arc<AtomicBool>,
    mut on_chunk: impl FnMut(&[f32]),
) -> Result<(), String> {
    let fmt = WaveFormatEx {
        format_tag: WAVE_FORMAT_PCM,
        channels: 1,
        samples_per_sec: SAMPLE_RATE,
        avg_bytes_per_sec: SAMPLE_RATE * 2,
        block_align: 2,
        bits_per_sample: 16,
        cb_size: 0,
    };
    let mut handle: *mut c_void = null_mut();
    let res = unsafe { waveInOpen(&mut handle, WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL) };
    if res != MMSYSERR_NOERROR || handle.is_null() {
        return Err(format!("无法打开默认麦克风（winmm 错误码 {res}）"));
    }

    let mut bufs: Vec<Vec<u8>> = (0..NUM_BUFFERS)
        .map(|_| vec![0_u8; CHUNK_SAMPLES * 2])
        .collect();
    let mut headers: Vec<WaveHdr> = bufs
        .iter_mut()
        .map(|b| WaveHdr {
            data: b.as_mut_ptr(),
            buffer_length: b.len() as u32,
            bytes_recorded: 0,
            user: 0,
            flags: 0,
            loops: 0,
            next: null_mut(),
            reserved: 0,
        })
        .collect();

    let hdr_size = size_of::<WaveHdr>() as u32;
    for hdr in &mut headers {
        unsafe {
            let _ = waveInPrepareHeader(handle, hdr, hdr_size);
            let _ = waveInAddBuffer(handle, hdr, hdr_size);
        }
    }
    if unsafe { waveInStart(handle) } != MMSYSERR_NOERROR {
        unsafe {
            let _ = waveInReset(handle);
            for hdr in &mut headers {
                let _ = waveInUnprepareHeader(handle, hdr, hdr_size);
            }
            let _ = waveInClose(handle);
        }
        return Err("启动麦克风录音失败".to_owned());
    }

    let max_samples = SAMPLE_RATE as usize * 60;
    let mut total_samples = 0usize;
    let mut chunk_f32 = Vec::with_capacity(CHUNK_SAMPLES);
    while running.load(Ordering::Acquire) && total_samples < max_samples {
        let mut any_ready = false;
        for (i, hdr) in headers.iter_mut().enumerate() {
            if (hdr.flags & WHDR_DONE) != 0 {
                any_ready = true;
                let recorded = (hdr.bytes_recorded as usize).min(bufs[i].len());
                chunk_f32.clear();
                for pair in bufs[i][..recorded].as_chunks::<2>().0 {
                    let s = i16::from_le_bytes(*pair);
                    chunk_f32.push(f32::from(s) / 32768.0);
                }
                if !chunk_f32.is_empty() {
                    total_samples += chunk_f32.len();
                    on_chunk(&chunk_f32);
                }
                hdr.bytes_recorded = 0;
                unsafe {
                    let _ = waveInAddBuffer(handle, hdr, hdr_size);
                }
            }
        }
        if !any_ready {
            std::thread::sleep(Duration::from_millis(18));
        }
    }

    unsafe {
        let _ = waveInReset(handle);
        for (i, hdr) in headers.iter_mut().enumerate() {
            if (hdr.flags & WHDR_DONE) != 0 && hdr.bytes_recorded > 0 {
                let recorded = (hdr.bytes_recorded as usize).min(bufs[i].len());
                chunk_f32.clear();
                for pair in bufs[i][..recorded].as_chunks::<2>().0 {
                    let s = i16::from_le_bytes(*pair);
                    chunk_f32.push(f32::from(s) / 32768.0);
                }
                if !chunk_f32.is_empty() {
                    on_chunk(&chunk_f32);
                }
            }
            let _ = waveInUnprepareHeader(handle, hdr, hdr_size);
        }
        let _ = waveInClose(handle);
    }

    Ok(())
}
