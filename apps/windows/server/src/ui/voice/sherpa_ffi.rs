//! `sherpa-onnx` v2.0.4 C-API 动态加载桥（`sherpa-onnx\sherpa-onnx-c-api.dll`）：
//! 支持 4 套离线模型组合的实时流式识别：
//! - `sensevoice-vad`：Silero VAD（0.60s 温和断句）+ SenseVoiceSmall int8（固定中文 + 首尾静音补白）；
//! - `zipformer-zh-2025-punct` / `zipformer-bilingual-punct`：真流式 Transducer + CT-Transformer 标点；
//! - `paraformer-bilingual-punct`：真流式 Paraformer + CT-Transformer 标点。

use std::ffi::{CStr, CString, c_void};
use std::mem::{transmute, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::Mutex;

use qingjian_download::voice::VoicePreset;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::core::s;

use super::capture::SAMPLE_RATE;
use super::sherpa_types::*;

const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
const VAD_WINDOW: usize = 512;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(
        lp_lib_file_name: *const u16,
        h_file: *mut c_void,
        dw_flags: u32,
    ) -> *mut c_void;
}

struct Api {
    _module: HMODULE,
    create_off_rec: FnCreateOffRec,
    destroy_off_rec: FnDestroyPtr,
    create_off_stream: FnCreateStream,
    destroy_off_stream: FnDestroyPtr,
    accept_offline: FnAcceptWave,
    decode_offline: FnDecode,
    off_result_json: FnOffResultJson,
    destroy_off_json: FnDestroyStr,
    create_on_rec: FnCreateOnRec,
    destroy_on_rec: FnDestroyPtr,
    create_on_stream: FnCreateStream,
    destroy_on_stream: FnDestroyPtr,
    accept_online: FnAcceptWave,
    on_ready: FnOnReady,
    decode_online: FnDecode,
    on_result_json: FnOnResultJson,
    destroy_on_json: FnDestroyStr,
    on_endpoint: FnOnEndpoint,
    on_reset: FnOnReset,
    on_input_finished: FnOnInputFinished,
    create_punct: FnCreatePunct,
    destroy_punct: FnDestroyPtr,
    add_punct: FnAddPunct,
    free_punct_text: FnDestroyStr,
    create_vad: FnCreateVad,
    destroy_vad: FnDestroyPtr,
    vad_accept: FnVadAccept,
    vad_empty: FnVadEmpty,
    vad_front: FnVadFront,
    vad_pop: FnDestroyPtr,
    vad_flush: FnDestroyPtr,
    vad_reset: FnDestroyPtr,
    destroy_seg: FnDestroySeg,
}

enum Backend {
    SenseVoice {
        rec: *const c_void,
        vad: *const c_void,
    },
    Online {
        rec: *const c_void,
        punct: *const c_void,
    },
}

struct CachedEngine {
    preset_id: String,
    hotwords_stamp: Option<(u64, u64)>,
    api: Api,
    backend: Backend,
}

// 原始 C 指针仅在 `ENGINE` Mutex 内串行访问。
unsafe impl Send for CachedEngine {}

impl Drop for CachedEngine {
    fn drop(&mut self) {
        unsafe {
            match self.backend {
                Backend::SenseVoice { rec, vad } => {
                    if !vad.is_null() {
                        (self.api.destroy_vad)(vad);
                    }
                    if !rec.is_null() {
                        (self.api.destroy_off_rec)(rec);
                    }
                }
                Backend::Online { rec, punct } => {
                    if !punct.is_null() {
                        (self.api.destroy_punct)(punct);
                    }
                    if !rec.is_null() {
                        (self.api.destroy_on_rec)(rec);
                    }
                }
            }
        }
    }
}

static ENGINE: Mutex<Option<CachedEngine>> = Mutex::new(None);

/// 检查同目录或 `sherpa-onnx\` 子目录是否存在 `sherpa-onnx-c-api.dll`。
pub(super) fn runtime_available() -> bool {
    sibling_dll_path().is_some_and(|p| p.is_file())
}

fn sibling_dll_path() -> Option<std::path::PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let isolated = dir.join("sherpa-onnx").join("sherpa-onnx-c-api.dll");
    if isolated.is_file() {
        return Some(isolated);
    }
    Some(dir.join("sherpa-onnx-c-api.dll"))
}

fn load_api() -> Result<Api, String> {
    let dll_path = sibling_dll_path()
        .filter(|p| p.is_file())
        .unwrap_or_else(|| std::path::PathBuf::from("sherpa-onnx-c-api.dll"));
    let wide: Vec<u16> = dll_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let raw = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )
    };
    if raw.is_null() {
        return Err("无法加载 sherpa-onnx-c-api.dll（请检查 sherpa-onnx 目录完整性）".to_owned());
    }
    let module = HMODULE(raw);

    macro_rules! sym {
        ($name:literal, $ty:ty) => {{
            let addr = unsafe { GetProcAddress(module, s!($name)) }
                .ok_or_else(|| format!("sherpa-onnx-c-api.dll 缺少导出符号 {}", $name))?;
            unsafe { transmute::<unsafe extern "system" fn() -> isize, $ty>(addr) }
        }};
    }

    Ok(Api {
        _module: module,
        create_off_rec: sym!("SherpaOnnxCreateOfflineRecognizer", FnCreateOffRec),
        destroy_off_rec: sym!("SherpaOnnxDestroyOfflineRecognizer", FnDestroyPtr),
        create_off_stream: sym!("SherpaOnnxCreateOfflineStream", FnCreateStream),
        destroy_off_stream: sym!("SherpaOnnxDestroyOfflineStream", FnDestroyPtr),
        accept_offline: sym!("SherpaOnnxAcceptWaveformOffline", FnAcceptWave),
        decode_offline: sym!("SherpaOnnxDecodeOfflineStream", FnDecode),
        off_result_json: sym!("SherpaOnnxGetOfflineStreamResultAsJson", FnOffResultJson),
        destroy_off_json: sym!("SherpaOnnxDestroyOfflineStreamResultJson", FnDestroyStr),
        create_on_rec: sym!("SherpaOnnxCreateOnlineRecognizer", FnCreateOnRec),
        destroy_on_rec: sym!("SherpaOnnxDestroyOnlineRecognizer", FnDestroyPtr),
        create_on_stream: sym!("SherpaOnnxCreateOnlineStream", FnCreateStream),
        destroy_on_stream: sym!("SherpaOnnxDestroyOnlineStream", FnDestroyPtr),
        accept_online: sym!("SherpaOnnxOnlineStreamAcceptWaveform", FnAcceptWave),
        on_ready: sym!("SherpaOnnxIsOnlineStreamReady", FnOnReady),
        decode_online: sym!("SherpaOnnxDecodeOnlineStream", FnDecode),
        on_result_json: sym!("SherpaOnnxGetOnlineStreamResultAsJson", FnOnResultJson),
        destroy_on_json: sym!("SherpaOnnxDestroyOnlineStreamResultJson", FnDestroyStr),
        on_endpoint: sym!("SherpaOnnxOnlineStreamIsEndpoint", FnOnEndpoint),
        on_reset: sym!("SherpaOnnxOnlineStreamReset", FnOnReset),
        on_input_finished: sym!("SherpaOnnxOnlineStreamInputFinished", FnOnInputFinished),
        create_punct: sym!("SherpaOnnxCreateOfflinePunctuation", FnCreatePunct),
        destroy_punct: sym!("SherpaOnnxDestroyOfflinePunctuation", FnDestroyPtr),
        add_punct: sym!("SherpaOfflinePunctuationAddPunct", FnAddPunct),
        free_punct_text: sym!("SherpaOfflinePunctuationFreeText", FnDestroyStr),
        create_vad: sym!("SherpaOnnxCreateVoiceActivityDetector", FnCreateVad),
        destroy_vad: sym!("SherpaOnnxDestroyVoiceActivityDetector", FnDestroyPtr),
        vad_accept: sym!("SherpaOnnxVoiceActivityDetectorAcceptWaveform", FnVadAccept),
        vad_empty: sym!("SherpaOnnxVoiceActivityDetectorEmpty", FnVadEmpty),
        vad_front: sym!("SherpaOnnxVoiceActivityDetectorFront", FnVadFront),
        vad_pop: sym!("SherpaOnnxVoiceActivityDetectorPop", FnDestroyPtr),
        vad_flush: sym!("SherpaOnnxVoiceActivityDetectorFlush", FnDestroyPtr),
        vad_reset: sym!("SherpaOnnxVoiceActivityDetectorReset", FnDestroyPtr),
        destroy_seg: sym!("SherpaOnnxDestroySpeechSegment", FnDestroySeg),
    })
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|e| format!("路径包含非法空字符：{e}"))
}

fn role_path(models_root: &Path, preset: &VoicePreset, role: &str) -> Result<CString, String> {
    let rel = preset
        .files
        .iter()
        .find(|f| f.role == role)
        .map(|f| f.local.as_str())
        .ok_or_else(|| format!("预设 {} 缺少 {role} 文件定义", preset.id))?;
    cstr(&models_root.join(rel).to_string_lossy())
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some((meta.len(), mtime))
}

fn ensure_engine(
    models_root: &Path,
    preset: &VoicePreset,
    habit_synergy: bool,
) -> Result<(), String> {
    let hw_path = models_root.join("voice-hotwords.txt");
    let use_hotwords = habit_synergy && preset.kind == "online_transducer";
    let hw_stamp = use_hotwords.then(|| file_stamp(&hw_path)).flatten();

    let mut guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if guard
        .as_ref()
        .is_some_and(|e| e.preset_id == preset.id && e.hotwords_stamp == hw_stamp)
    {
        return Ok(());
    }
    *guard = None;

    let api = load_api()?;
    let provider = cstr("cpu")?;
    let decoding = cstr("greedy_search")?;
    let beam_decoding = cstr("modified_beam_search")?;
    let modeling_unit = cstr("cjkchar")?;
    let hw_cstr = hw_stamp
        .is_some()
        .then(|| cstr(&hw_path.to_string_lossy()).ok())
        .flatten();

    let backend = match preset.kind.as_str() {
        "sensevoice_vad" => {
            let model = role_path(models_root, preset, "model")?;
            let tokens = role_path(models_root, preset, "tokens")?;
            let vad_model = role_path(models_root, preset, "vad")?;
            let lang = cstr("zh")?;

            let mut cfg: OfflineRecognizerConfig = unsafe { zeroed() };
            cfg.feat_config.sample_rate = SAMPLE_RATE as i32;
            cfg.feat_config.feature_dim = 80;
            cfg.model_config.sense_voice.model = model.as_ptr();
            cfg.model_config.sense_voice.language = lang.as_ptr();
            cfg.model_config.sense_voice.use_itn = 1;
            cfg.model_config.tokens = tokens.as_ptr();
            cfg.model_config.num_threads = 2;
            cfg.model_config.provider = provider.as_ptr();
            cfg.decoding_method = decoding.as_ptr();

            let rec = unsafe { (api.create_off_rec)(&cfg) };
            if rec.is_null() {
                return Err("创建 SenseVoiceSmall 识别器失败（请检查模型完整性）".to_owned());
            }

            let mut vcfg: VadModelConfig = unsafe { zeroed() };
            vcfg.silero_vad.model = vad_model.as_ptr();
            vcfg.silero_vad.threshold = 0.5;
            vcfg.silero_vad.min_silence_duration = 0.60;
            vcfg.silero_vad.min_speech_duration = 0.25;
            vcfg.silero_vad.window_size = VAD_WINDOW as i32;
            vcfg.silero_vad.max_speech_duration = 12.0;
            vcfg.sample_rate = SAMPLE_RATE as i32;
            vcfg.num_threads = 1;
            vcfg.provider = provider.as_ptr();
            let vad = unsafe { (api.create_vad)(&vcfg, 30.0) };
            Backend::SenseVoice { rec, vad }
        }
        "online_transducer" | "online_paraformer" => {
            let encoder = role_path(models_root, preset, "encoder")?;
            let decoder = role_path(models_root, preset, "decoder")?;
            let tokens = role_path(models_root, preset, "tokens")?;
            let joiner = if preset.kind == "online_transducer" {
                Some(role_path(models_root, preset, "joiner")?)
            } else {
                None
            };

            let mut cfg: OnlineRecognizerConfig = unsafe { zeroed() };
            cfg.feat_config.sample_rate = SAMPLE_RATE as i32;
            cfg.feat_config.feature_dim = 80;
            if let Some(j) = &joiner {
                cfg.model_config.transducer.encoder = encoder.as_ptr();
                cfg.model_config.transducer.decoder = decoder.as_ptr();
                cfg.model_config.transducer.joiner = j.as_ptr();
            } else {
                cfg.model_config.paraformer.encoder = encoder.as_ptr();
                cfg.model_config.paraformer.decoder = decoder.as_ptr();
            }
            cfg.model_config.tokens = tokens.as_ptr();
            cfg.model_config.num_threads = 2;
            cfg.model_config.provider = provider.as_ptr();
            if let Some(hw) = &hw_cstr {
                // sherpa-onnx C++ EncodeHotwords 要求启用热词时 modeling_unit 必须非空，否则直接 exit(-1)
                cfg.model_config.modeling_unit = modeling_unit.as_ptr();
                cfg.decoding_method = beam_decoding.as_ptr();
                cfg.max_active_paths = 4;
                cfg.hotwords_file = hw.as_ptr();
                cfg.hotwords_score = 1.5;
            } else {
                cfg.decoding_method = decoding.as_ptr();
            }
            cfg.enable_endpoint = 1;
            cfg.rule1_min_trailing_silence = 2.0;
            cfg.rule2_min_trailing_silence = 0.8;
            cfg.rule3_min_utterance_length = 15.0;

            let rec = unsafe { (api.create_on_rec)(&cfg) };
            if rec.is_null() {
                return Err(format!("创建流式识别器失败（{}）", preset.name));
            }

            let punct = role_path(models_root, preset, "punct")
                .ok()
                .map(|p_path| {
                    let mut pcfg: OfflinePunctConfig = unsafe { zeroed() };
                    pcfg.model.ct_transformer = p_path.as_ptr();
                    pcfg.model.num_threads = 1;
                    pcfg.model.provider = provider.as_ptr();
                    unsafe { (api.create_punct)(&pcfg) }
                })
                .unwrap_or(std::ptr::null());

            Backend::Online { rec, punct }
        }
        other => return Err(format!("不支持的离线语音模型类型：{other}")),
    };

    *guard = Some(CachedEngine {
        preset_id: preset.id.clone(),
        hotwords_stamp: hw_stamp,
        api,
        backend,
    });
    Ok(())
}

/// 实时流式语音会话：边录音边解码，每遇自然停顿立即回调 `on_commit` 上屏，结束时冲刷尾段。
pub(super) fn run_streaming_session(
    models_root: &Path,
    preset: &VoicePreset,
    habit_synergy: bool,
    running: std::sync::Arc<std::sync::atomic::AtomicBool>,
    mut on_commit: impl FnMut(&str),
) -> Result<(), String> {
    ensure_engine(models_root, preset, habit_synergy)?;
    let guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let engine = guard.as_ref().ok_or("离线语音引擎未初始化")?;

    match engine.backend {
        Backend::SenseVoice { rec, vad } => {
            if !vad.is_null() {
                unsafe { (engine.api.vad_reset)(vad) };
            }
            let mut vad_buf: Vec<f32> = Vec::with_capacity(VAD_WINDOW * 4);
            let mut fallback: Vec<f32> = Vec::with_capacity(SAMPLE_RATE as usize * 6);
            let mut emitted_any = false;

            super::capture::record_streaming(running, |chunk| {
                fallback.extend_from_slice(chunk);
                if vad.is_null() {
                    return;
                }
                vad_buf.extend_from_slice(chunk);
                while vad_buf.len() >= VAD_WINDOW {
                    unsafe {
                        (engine.api.vad_accept)(vad, vad_buf.as_ptr(), VAD_WINDOW as i32);
                    }
                    vad_buf.drain(..VAD_WINDOW);
                }
                for seg_text in drain_vad_segments(&engine.api, rec, vad) {
                    emitted_any = true;
                    on_commit(&seg_text);
                }
            })?;

            if !vad.is_null() {
                if !vad_buf.is_empty() {
                    let mut padded = [0.0_f32; VAD_WINDOW];
                    let rem = vad_buf.len().min(VAD_WINDOW);
                    padded[..rem].copy_from_slice(&vad_buf[..rem]);
                    unsafe { (engine.api.vad_accept)(vad, padded.as_ptr(), VAD_WINDOW as i32) };
                }
                unsafe { (engine.api.vad_flush)(vad) };
                for seg_text in drain_vad_segments(&engine.api, rec, vad) {
                    emitted_any = true;
                    on_commit(&seg_text);
                }
            }
            if !emitted_any && fallback.len() >= SAMPLE_RATE as usize / 10 {
                let piece = decode_offline_slice(&engine.api, rec, &fallback);
                if !piece.is_empty() {
                    on_commit(&piece);
                }
            }
            Ok(())
        }
        Backend::Online { rec, punct } => {
            let stream = unsafe { (engine.api.create_on_stream)(rec) };
            if stream.is_null() {
                return Err("创建流式识别流失败".to_owned());
            }
            let res = super::capture::record_streaming(running, |chunk| unsafe {
                (engine.api.accept_online)(
                    stream,
                    SAMPLE_RATE as i32,
                    chunk.as_ptr(),
                    chunk.len() as i32,
                );
                while (engine.api.on_ready)(rec, stream) != 0 {
                    (engine.api.decode_online)(rec, stream);
                }
                if (engine.api.on_endpoint)(rec, stream) != 0 {
                    let raw = read_online_text(&engine.api, rec, stream);
                    (engine.api.on_reset)(rec, stream);
                    let final_text = apply_punct(&engine.api, punct, &raw);
                    if !final_text.is_empty() {
                        on_commit(&final_text);
                    }
                }
            });
            // 结束录音：补 0.4s 尾静音冲刷流式上下文并补标点上屏
            unsafe {
                let tail = [0.0_f32; 6400];
                (engine.api.accept_online)(
                    stream,
                    SAMPLE_RATE as i32,
                    tail.as_ptr(),
                    tail.len() as i32,
                );
                (engine.api.on_input_finished)(stream);
                while (engine.api.on_ready)(rec, stream) != 0 {
                    (engine.api.decode_online)(rec, stream);
                }
                let raw = read_online_text(&engine.api, rec, stream);
                (engine.api.destroy_on_stream)(stream);
                let final_text = apply_punct(&engine.api, punct, &raw);
                if !final_text.is_empty() {
                    on_commit(&final_text);
                }
            }
            res
        }
    }
}

fn drain_vad_segments(api: &Api, rec: *const c_void, vad: *const c_void) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        while (api.vad_empty)(vad) == 0 {
            let seg = (api.vad_front)(vad);
            (api.vad_pop)(vad);
            if !seg.is_null() {
                let seg_ref = &*seg;
                if !seg_ref.samples.is_null() && seg_ref.n > 0 {
                    let slice = std::slice::from_raw_parts(seg_ref.samples, seg_ref.n as usize);
                    let piece = decode_offline_slice(api, rec, slice);
                    if !piece.is_empty() {
                        out.push(piece);
                    }
                }
                (api.destroy_seg)(seg);
            }
        }
    }
    out
}

fn decode_offline_slice(api: &Api, rec: *const c_void, samples: &[f32]) -> String {
    // 前后各补 0.15s 静音，避免 SenseVoiceSmall 在截断边缘吞掉首尾字
    const EDGE_PAD: usize = 2400;
    let mut padded = Vec::with_capacity(samples.len() + EDGE_PAD * 2);
    padded.resize(EDGE_PAD, 0.0);
    padded.extend_from_slice(samples);
    padded.resize(padded.len() + EDGE_PAD, 0.0);
    unsafe {
        let stream = (api.create_off_stream)(rec);
        if stream.is_null() {
            return String::new();
        }
        (api.accept_offline)(
            stream,
            SAMPLE_RATE as i32,
            padded.as_ptr(),
            padded.len() as i32,
        );
        (api.decode_offline)(rec, stream);
        let raw_ptr = (api.off_result_json)(stream);
        let text = parse_json_text(raw_ptr, api.destroy_off_json);
        (api.destroy_off_stream)(stream);
        text
    }
}

fn read_online_text(api: &Api, rec: *const c_void, stream: *const c_void) -> String {
    let raw_ptr = unsafe { (api.on_result_json)(rec, stream) };
    parse_json_text(raw_ptr, api.destroy_on_json)
}

fn parse_json_text(raw_ptr: *const std::ffi::c_char, destroy: FnDestroyStr) -> String {
    if raw_ptr.is_null() {
        return String::new();
    }
    let s = unsafe { CStr::from_ptr(raw_ptr).to_string_lossy().into_owned() };
    unsafe { destroy(raw_ptr) };
    serde_json::from_str::<serde_json::Value>(&s)
        .ok()
        .and_then(|v| v.get("text")?.as_str().map(|t| t.trim().to_owned()))
        .unwrap_or_default()
}

fn apply_punct(api: &Api, punct: *const c_void, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || punct.is_null() {
        return trimmed.to_owned();
    }
    let Ok(c_in) = CString::new(trimmed) else {
        return trimmed.to_owned();
    };
    let out_ptr = unsafe { (api.add_punct)(punct, c_in.as_ptr()) };
    if out_ptr.is_null() {
        return trimmed.to_owned();
    }
    let text = unsafe { CStr::from_ptr(out_ptr).to_string_lossy().trim().to_owned() };
    unsafe { (api.free_punct_text)(out_ptr) };
    if text.is_empty() {
        trimmed.to_owned()
    } else {
        text
    }
}
