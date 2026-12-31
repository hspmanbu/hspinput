//! `sherpa-onnx` v2.0.4 C-API 动态加载桥（`sherpa-onnx\sherpa-onnx-c-api.dll`）：
//! 运行时通过 `LoadLibraryExW(LOAD_WITH_ALTERED_SEARCH_PATH)` + `GetProcAddress` 加载，
//! 将其附带的 `onnxruntime.dll` 隔离在 `sherpa-onnx\` 子目录内，避免与知意模型使用的根目录 `onnxruntime.dll` 冲突。

use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::{transmute, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::Mutex;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::core::s;

use super::capture::SAMPLE_RATE;

const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(
        lp_lib_file_name: *const u16,
        h_file: *mut c_void,
        dw_flags: u32,
    ) -> *mut c_void;
}

const VAD_WINDOW: usize = 512;

#[repr(C)]
struct FeatureConfig {
    sample_rate: i32,
    feature_dim: i32,
}

#[repr(C)]
struct TransducerCfg {
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
}

#[repr(C)]
struct SingleModelCfg {
    model: *const c_char,
}

#[repr(C)]
struct WhisperCfg {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    task: *const c_char,
    tail_paddings: i32,
    enable_token_timestamps: i32,
    enable_segment_timestamps: i32,
}

#[repr(C)]
struct SenseVoiceCfg {
    model: *const c_char,
    language: *const c_char,
    use_itn: i32,
}

#[repr(C)]
struct MoonshineCfg {
    preprocessor: *const c_char,
    encoder: *const c_char,
    uncached_decoder: *const c_char,
    cached_decoder: *const c_char,
    merged_decoder: *const c_char,
}

#[repr(C)]
struct EncDecCfg {
    encoder: *const c_char,
    decoder: *const c_char,
}

#[repr(C)]
struct CanaryCfg {
    encoder: *const c_char,
    decoder: *const c_char,
    src_lang: *const c_char,
    tgt_lang: *const c_char,
    use_pnc: i32,
}

#[repr(C)]
struct FunAsrNanoCfg {
    encoder_adaptor: *const c_char,
    llm: *const c_char,
    embedding: *const c_char,
    tokenizer: *const c_char,
    system_prompt: *const c_char,
    user_prompt: *const c_char,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    language: *const c_char,
    itn: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct Qwen3AsrCfg {
    conv_frontend: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    tokenizer: *const c_char,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct CohereCfg {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    use_punct: i32,
    use_itn: i32,
}

#[repr(C)]
struct OfflineModelConfig {
    transducer: TransducerCfg,
    paraformer: SingleModelCfg,
    nemo_ctc: SingleModelCfg,
    whisper: WhisperCfg,
    tdnn: SingleModelCfg,
    tokens: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    telespeech_ctc: *const c_char,
    sense_voice: SenseVoiceCfg,
    moonshine: MoonshineCfg,
    fire_red_asr: EncDecCfg,
    dolphin: SingleModelCfg,
    zipformer_ctc: SingleModelCfg,
    canary: CanaryCfg,
    wenet_ctc: SingleModelCfg,
    omnilingual: SingleModelCfg,
    medasr: SingleModelCfg,
    funasr_nano: FunAsrNanoCfg,
    fire_red_asr_ctc: SingleModelCfg,
    qwen3_asr: Qwen3AsrCfg,
    cohere_transcribe: CohereCfg,
    w2v_bert_ctc: SingleModelCfg,
    kaldi: SingleModelCfg,
}

#[repr(C)]
struct OfflineLmConfig {
    model: *const c_char,
    scale: f32,
}

#[repr(C)]
struct HomophoneReplacerConfig {
    dict_dir: *const c_char,
    lexicon: *const c_char,
    rule_fsts: *const c_char,
}

#[repr(C)]
struct CtcFstDecoderConfig {
    graph: *const c_char,
    max_active: i32,
}

#[repr(C)]
struct OfflineRecognizerConfig {
    feat_config: FeatureConfig,
    model_config: OfflineModelConfig,
    lm_config: OfflineLmConfig,
    decoding_method: *const c_char,
    max_active_paths: i32,
    hotwords_file: *const c_char,
    hotwords_score: f32,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: f32,
    hr: HomophoneReplacerConfig,
    ctc_fst_decoder_config: CtcFstDecoderConfig,
}

#[repr(C)]
struct SileroVadConfig {
    model: *const c_char,
    threshold: f32,
    min_silence_duration: f32,
    min_speech_duration: f32,
    window_size: i32,
    max_speech_duration: f32,
}

#[repr(C)]
struct VadModelConfig {
    silero_vad: SileroVadConfig,
    sample_rate: i32,
    num_threads: i32,
    provider: *const c_char,
    debug: i32,
    ten_vad: SileroVadConfig,
}

#[repr(C)]
struct SpeechSegment {
    start: i64,
    samples: *mut f32,
    n: i32,
}

type FnCreateRec = unsafe extern "C" fn(*const OfflineRecognizerConfig) -> *const c_void;
type FnDestroyRec = unsafe extern "C" fn(*const c_void);
type FnCreateStream = unsafe extern "C" fn(*const c_void) -> *const c_void;
type FnDestroyStream = unsafe extern "C" fn(*const c_void);
type FnAcceptOffline = unsafe extern "C" fn(*const c_void, i32, *const f32, i32);
type FnDecodeOffline = unsafe extern "C" fn(*const c_void, *const c_void);
type FnResultJson = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FnDestroyJson = unsafe extern "C" fn(*const c_char);
type FnCreateVad = unsafe extern "C" fn(*const VadModelConfig, f32) -> *const c_void;
type FnDestroyVad = unsafe extern "C" fn(*const c_void);
type FnVadAccept = unsafe extern "C" fn(*const c_void, *const f32, i32);
type FnVadEmpty = unsafe extern "C" fn(*const c_void) -> i32;
type FnVadFront = unsafe extern "C" fn(*const c_void) -> *const SpeechSegment;
type FnVadPop = unsafe extern "C" fn(*const c_void);
type FnVadFlush = unsafe extern "C" fn(*const c_void);
type FnVadReset = unsafe extern "C" fn(*const c_void);
type FnDestroySeg = unsafe extern "C" fn(*const SpeechSegment);

struct Api {
    _module: HMODULE,
    create_rec: FnCreateRec,
    destroy_rec: FnDestroyRec,
    create_stream: FnCreateStream,
    destroy_stream: FnDestroyStream,
    accept_offline: FnAcceptOffline,
    decode_offline: FnDecodeOffline,
    result_json: FnResultJson,
    destroy_json: FnDestroyJson,
    create_vad: FnCreateVad,
    destroy_vad: FnDestroyVad,
    vad_accept: FnVadAccept,
    vad_empty: FnVadEmpty,
    vad_front: FnVadFront,
    vad_pop: FnVadPop,
    vad_flush: FnVadFlush,
    vad_reset: FnVadReset,
    destroy_seg: FnDestroySeg,
}

struct CachedEngine {
    api: Api,
    rec: *const c_void,
    vad: *const c_void,
}

// 原始 C 指针仅在 `ENGINE` Mutex 内串行访问。
unsafe impl Send for CachedEngine {}

impl Drop for CachedEngine {
    fn drop(&mut self) {
        unsafe {
            if !self.vad.is_null() {
                (self.api.destroy_vad)(self.vad);
            }
            if !self.rec.is_null() {
                (self.api.destroy_rec)(self.rec);
            }
        }
    }
}

static ENGINE: Mutex<Option<CachedEngine>> = Mutex::new(None);

/// 检查同目录或系统路径是否存在 `sherpa-onnx-c-api.dll`。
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
        create_rec: sym!("SherpaOnnxCreateOfflineRecognizer", FnCreateRec),
        destroy_rec: sym!("SherpaOnnxDestroyOfflineRecognizer", FnDestroyRec),
        create_stream: sym!("SherpaOnnxCreateOfflineStream", FnCreateStream),
        destroy_stream: sym!("SherpaOnnxDestroyOfflineStream", FnDestroyStream),
        accept_offline: sym!("SherpaOnnxAcceptWaveformOffline", FnAcceptOffline),
        decode_offline: sym!("SherpaOnnxDecodeOfflineStream", FnDecodeOffline),
        result_json: sym!("SherpaOnnxGetOfflineStreamResultAsJson", FnResultJson),
        destroy_json: sym!("SherpaOnnxDestroyOfflineStreamResultJson", FnDestroyJson),
        create_vad: sym!("SherpaOnnxCreateVoiceActivityDetector", FnCreateVad),
        destroy_vad: sym!("SherpaOnnxDestroyVoiceActivityDetector", FnDestroyVad),
        vad_accept: sym!("SherpaOnnxVoiceActivityDetectorAcceptWaveform", FnVadAccept),
        vad_empty: sym!("SherpaOnnxVoiceActivityDetectorEmpty", FnVadEmpty),
        vad_front: sym!("SherpaOnnxVoiceActivityDetectorFront", FnVadFront),
        vad_pop: sym!("SherpaOnnxVoiceActivityDetectorPop", FnVadPop),
        vad_flush: sym!("SherpaOnnxVoiceActivityDetectorFlush", FnVadFlush),
        vad_reset: sym!("SherpaOnnxVoiceActivityDetectorReset", FnVadReset),
        destroy_seg: sym!("SherpaOnnxDestroySpeechSegment", FnDestroySeg),
    })
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|e| format!("路径包含非法空字符：{e}"))
}

fn ensure_engine(model_dir: &Path) -> Result<(), String> {
    let mut guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return Ok(());
    }
    let api = load_api()?;
    let model = cstr(&model_dir.join("model.int8.onnx").to_string_lossy())?;
    let tokens = cstr(&model_dir.join("tokens.txt").to_string_lossy())?;
    let vad_model = cstr(&model_dir.join("silero_vad.onnx").to_string_lossy())?;
    let lang = cstr("auto")?;
    let provider = cstr("cpu")?;
    let decoding = cstr("greedy_search")?;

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

    let rec = unsafe { (api.create_rec)(&cfg) };
    if rec.is_null() {
        return Err("创建 SenseVoiceSmall 离线识别器失败（请检查模型文件完整性）".to_owned());
    }

    let mut vcfg: VadModelConfig = unsafe { zeroed() };
    vcfg.silero_vad.model = vad_model.as_ptr();
    vcfg.silero_vad.threshold = 0.5;
    vcfg.silero_vad.min_silence_duration = 0.35;
    vcfg.silero_vad.min_speech_duration = 0.25;
    vcfg.silero_vad.window_size = VAD_WINDOW as i32;
    vcfg.silero_vad.max_speech_duration = 12.0;
    vcfg.sample_rate = SAMPLE_RATE as i32;
    vcfg.num_threads = 1;
    vcfg.provider = provider.as_ptr();
    let vad = unsafe { (api.create_vad)(&vcfg, 30.0) };

    *guard = Some(CachedEngine { api, rec, vad });
    Ok(())
}

/// 解码一段 16kHz 单声道归一化 `f32` PCM 音频，返回识别文本（带自动标点与 ITN）。
pub(super) fn decode(model_dir: &Path, samples: &[f32]) -> Result<String, String> {
    if samples.len() < SAMPLE_RATE as usize / 10 {
        return Ok(String::new());
    }
    ensure_engine(model_dir)?;
    let guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let engine = guard.as_ref().ok_or("离线语音引擎未初始化")?;

    let mut parts = Vec::new();
    if !engine.vad.is_null() {
        unsafe {
            (engine.api.vad_reset)(engine.vad);
            let mut off = 0;
            while off + VAD_WINDOW <= samples.len() {
                (engine.api.vad_accept)(engine.vad, samples[off..].as_ptr(), VAD_WINDOW as i32);
                off += VAD_WINDOW;
            }
            if off < samples.len() {
                let mut padded = [0.0_f32; VAD_WINDOW];
                let rem = samples.len() - off;
                padded[..rem].copy_from_slice(&samples[off..]);
                (engine.api.vad_accept)(engine.vad, padded.as_ptr(), VAD_WINDOW as i32);
            }
            (engine.api.vad_flush)(engine.vad);
            while (engine.api.vad_empty)(engine.vad) == 0 {
                let seg = (engine.api.vad_front)(engine.vad);
                (engine.api.vad_pop)(engine.vad);
                if !seg.is_null() {
                    let seg_ref = &*seg;
                    if !seg_ref.samples.is_null() && seg_ref.n > 0 {
                        let slice = std::slice::from_raw_parts(seg_ref.samples, seg_ref.n as usize);
                        let piece = decode_slice(engine, slice);
                        if !piece.is_empty() {
                            parts.push(piece);
                        }
                    }
                    (engine.api.destroy_seg)(seg);
                }
            }
        }
    }

    if parts.is_empty() {
        let piece = decode_slice(engine, samples);
        if !piece.is_empty() {
            parts.push(piece);
        }
    }
    Ok(parts.join(""))
}

fn decode_slice(engine: &CachedEngine, samples: &[f32]) -> String {
    unsafe {
        let stream = (engine.api.create_stream)(engine.rec);
        if stream.is_null() {
            return String::new();
        }
        (engine.api.accept_offline)(
            stream,
            SAMPLE_RATE as i32,
            samples.as_ptr(),
            samples.len() as i32,
        );
        (engine.api.decode_offline)(engine.rec, stream);
        let raw_ptr = (engine.api.result_json)(stream);
        let text = if raw_ptr.is_null() {
            String::new()
        } else {
            let s = CStr::from_ptr(raw_ptr).to_string_lossy().into_owned();
            (engine.api.destroy_json)(raw_ptr);
            serde_json::from_str::<serde_json::Value>(&s)
                .ok()
                .and_then(|v| v.get("text")?.as_str().map(|t| t.trim().to_owned()))
                .unwrap_or_default()
        };
        (engine.api.destroy_stream)(stream);
        text
    }
}
