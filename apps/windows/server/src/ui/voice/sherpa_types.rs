//! `sherpa-onnx` v2.0.4 C-API 结构体与函数指针签名（离线识别 + 流式识别 + Silero VAD + CT-Transformer 标点）。
//! 字段顺序与 `sherpa-onnx/c-api/c-api.h` 严格对齐。

#![allow(dead_code)]

use std::ffi::{c_char, c_void};

#[repr(C)]
pub(super) struct FeatureConfig {
    pub(super) sample_rate: i32,
    pub(super) feature_dim: i32,
}

#[repr(C)]
pub(super) struct TransducerCfg {
    pub(super) encoder: *const c_char,
    pub(super) decoder: *const c_char,
    pub(super) joiner: *const c_char,
}

#[repr(C)]
pub(super) struct SingleModelCfg {
    pub(super) model: *const c_char,
}

#[repr(C)]
pub(super) struct EncDecCfg {
    pub(super) encoder: *const c_char,
    pub(super) decoder: *const c_char,
}

#[repr(C)]
pub(super) struct WhisperCfg {
    pub(super) encoder: *const c_char,
    pub(super) decoder: *const c_char,
    pub(super) language: *const c_char,
    pub(super) task: *const c_char,
    pub(super) tail_paddings: i32,
    pub(super) enable_token_timestamps: i32,
    pub(super) enable_segment_timestamps: i32,
}

#[repr(C)]
pub(super) struct SenseVoiceCfg {
    pub(super) model: *const c_char,
    pub(super) language: *const c_char,
    pub(super) use_itn: i32,
}

#[repr(C)]
pub(super) struct MoonshineCfg {
    pub(super) preprocessor: *const c_char,
    pub(super) encoder: *const c_char,
    pub(super) uncached_decoder: *const c_char,
    pub(super) cached_decoder: *const c_char,
    pub(super) merged_decoder: *const c_char,
}

#[repr(C)]
pub(super) struct CanaryCfg {
    pub(super) encoder: *const c_char,
    pub(super) decoder: *const c_char,
    pub(super) src_lang: *const c_char,
    pub(super) tgt_lang: *const c_char,
    pub(super) use_pnc: i32,
}

#[repr(C)]
pub(super) struct FunAsrNanoCfg {
    pub(super) encoder_adaptor: *const c_char,
    pub(super) llm: *const c_char,
    pub(super) embedding: *const c_char,
    pub(super) tokenizer: *const c_char,
    pub(super) system_prompt: *const c_char,
    pub(super) user_prompt: *const c_char,
    pub(super) max_new_tokens: i32,
    pub(super) temperature: f32,
    pub(super) top_p: f32,
    pub(super) seed: i32,
    pub(super) language: *const c_char,
    pub(super) itn: i32,
    pub(super) hotwords: *const c_char,
}

#[repr(C)]
pub(super) struct Qwen3AsrCfg {
    pub(super) conv_frontend: *const c_char,
    pub(super) encoder: *const c_char,
    pub(super) decoder: *const c_char,
    pub(super) tokenizer: *const c_char,
    pub(super) max_total_len: i32,
    pub(super) max_new_tokens: i32,
    pub(super) temperature: f32,
    pub(super) top_p: f32,
    pub(super) seed: i32,
    pub(super) hotwords: *const c_char,
}

#[repr(C)]
pub(super) struct CohereCfg {
    pub(super) encoder: *const c_char,
    pub(super) decoder: *const c_char,
    pub(super) language: *const c_char,
    pub(super) use_punct: i32,
    pub(super) use_itn: i32,
}

#[repr(C)]
pub(super) struct OfflineModelConfig {
    pub(super) transducer: TransducerCfg,
    pub(super) paraformer: SingleModelCfg,
    pub(super) nemo_ctc: SingleModelCfg,
    pub(super) whisper: WhisperCfg,
    pub(super) tdnn: SingleModelCfg,
    pub(super) tokens: *const c_char,
    pub(super) num_threads: i32,
    pub(super) debug: i32,
    pub(super) provider: *const c_char,
    pub(super) model_type: *const c_char,
    pub(super) modeling_unit: *const c_char,
    pub(super) bpe_vocab: *const c_char,
    pub(super) telespeech_ctc: *const c_char,
    pub(super) sense_voice: SenseVoiceCfg,
    pub(super) moonshine: MoonshineCfg,
    pub(super) fire_red_asr: EncDecCfg,
    pub(super) dolphin: SingleModelCfg,
    pub(super) zipformer_ctc: SingleModelCfg,
    pub(super) canary: CanaryCfg,
    pub(super) wenet_ctc: SingleModelCfg,
    pub(super) omnilingual: SingleModelCfg,
    pub(super) medasr: SingleModelCfg,
    pub(super) funasr_nano: FunAsrNanoCfg,
    pub(super) fire_red_asr_ctc: SingleModelCfg,
    pub(super) qwen3_asr: Qwen3AsrCfg,
    pub(super) cohere_transcribe: CohereCfg,
    pub(super) w2v_bert_ctc: SingleModelCfg,
    pub(super) kaldi: SingleModelCfg,
}

#[repr(C)]
pub(super) struct OfflineLmConfig {
    pub(super) model: *const c_char,
    pub(super) scale: f32,
}

#[repr(C)]
pub(super) struct HomophoneReplacerConfig {
    pub(super) dict_dir: *const c_char,
    pub(super) lexicon: *const c_char,
    pub(super) rule_fsts: *const c_char,
}

#[repr(C)]
pub(super) struct CtcFstDecoderConfig {
    pub(super) graph: *const c_char,
    pub(super) max_active: i32,
}

#[repr(C)]
pub(super) struct OfflineRecognizerConfig {
    pub(super) feat_config: FeatureConfig,
    pub(super) model_config: OfflineModelConfig,
    pub(super) lm_config: OfflineLmConfig,
    pub(super) decoding_method: *const c_char,
    pub(super) max_active_paths: i32,
    pub(super) hotwords_file: *const c_char,
    pub(super) hotwords_score: f32,
    pub(super) rule_fsts: *const c_char,
    pub(super) rule_fars: *const c_char,
    pub(super) blank_penalty: f32,
    pub(super) hr: HomophoneReplacerConfig,
    pub(super) ctc_fst_decoder_config: CtcFstDecoderConfig,
}

#[repr(C)]
pub(super) struct KaldiModelConfig {
    pub(super) model_dir: *const c_char,
}

#[repr(C)]
pub(super) struct OnlineModelConfig {
    pub(super) transducer: TransducerCfg,
    pub(super) paraformer: EncDecCfg,
    pub(super) zipformer2_ctc: SingleModelCfg,
    pub(super) tokens: *const c_char,
    pub(super) num_threads: i32,
    pub(super) provider: *const c_char,
    pub(super) debug: i32,
    pub(super) model_type: *const c_char,
    pub(super) modeling_unit: *const c_char,
    pub(super) bpe_vocab: *const c_char,
    pub(super) tokens_buf: *const c_char,
    pub(super) tokens_buf_size: i32,
    pub(super) nemo_ctc: SingleModelCfg,
    pub(super) t_one_ctc: SingleModelCfg,
    pub(super) kaldi: KaldiModelConfig,
}

#[repr(C)]
pub(super) struct OnlineRecognizerConfig {
    pub(super) feat_config: FeatureConfig,
    pub(super) model_config: OnlineModelConfig,
    pub(super) decoding_method: *const c_char,
    pub(super) max_active_paths: i32,
    pub(super) enable_endpoint: i32,
    pub(super) rule1_min_trailing_silence: f32,
    pub(super) rule2_min_trailing_silence: f32,
    pub(super) rule3_min_utterance_length: f32,
    pub(super) hotwords_file: *const c_char,
    pub(super) hotwords_score: f32,
    pub(super) ctc_fst_decoder_config: CtcFstDecoderConfig,
    pub(super) rule_fsts: *const c_char,
    pub(super) rule_fars: *const c_char,
    pub(super) blank_penalty: f32,
    pub(super) hotwords_buf: *const c_char,
    pub(super) hotwords_buf_size: i32,
    pub(super) hr: HomophoneReplacerConfig,
}

#[repr(C)]
pub(super) struct OfflinePunctModelConfig {
    pub(super) ct_transformer: *const c_char,
    pub(super) num_threads: i32,
    pub(super) debug: i32,
    pub(super) provider: *const c_char,
}

#[repr(C)]
pub(super) struct OfflinePunctConfig {
    pub(super) model: OfflinePunctModelConfig,
}

#[repr(C)]
pub(super) struct SileroVadConfig {
    pub(super) model: *const c_char,
    pub(super) threshold: f32,
    pub(super) min_silence_duration: f32,
    pub(super) min_speech_duration: f32,
    pub(super) window_size: i32,
    pub(super) max_speech_duration: f32,
}

#[repr(C)]
pub(super) struct VadModelConfig {
    pub(super) silero_vad: SileroVadConfig,
    pub(super) sample_rate: i32,
    pub(super) num_threads: i32,
    pub(super) provider: *const c_char,
    pub(super) debug: i32,
    pub(super) ten_vad: SileroVadConfig,
}

#[repr(C)]
pub(super) struct SpeechSegment {
    pub(super) start: i64,
    pub(super) samples: *mut f32,
    pub(super) n: i32,
}

pub(super) type FnCreateOffRec =
    unsafe extern "C" fn(*const OfflineRecognizerConfig) -> *const c_void;
pub(super) type FnDestroyPtr = unsafe extern "C" fn(*const c_void);
pub(super) type FnCreateStream = unsafe extern "C" fn(*const c_void) -> *const c_void;
pub(super) type FnAcceptWave = unsafe extern "C" fn(*const c_void, i32, *const f32, i32);
pub(super) type FnDecode = unsafe extern "C" fn(*const c_void, *const c_void);
pub(super) type FnOffResultJson = unsafe extern "C" fn(*const c_void) -> *const c_char;
pub(super) type FnDestroyStr = unsafe extern "C" fn(*const c_char);

pub(super) type FnCreateOnRec =
    unsafe extern "C" fn(*const OnlineRecognizerConfig) -> *const c_void;
pub(super) type FnOnReady = unsafe extern "C" fn(*const c_void, *const c_void) -> i32;
pub(super) type FnOnResultJson =
    unsafe extern "C" fn(*const c_void, *const c_void) -> *const c_char;
pub(super) type FnOnEndpoint = unsafe extern "C" fn(*const c_void, *const c_void) -> i32;
pub(super) type FnOnReset = unsafe extern "C" fn(*const c_void, *const c_void);
pub(super) type FnOnInputFinished = unsafe extern "C" fn(*const c_void);

pub(super) type FnCreatePunct = unsafe extern "C" fn(*const OfflinePunctConfig) -> *const c_void;
pub(super) type FnAddPunct = unsafe extern "C" fn(*const c_void, *const c_char) -> *const c_char;

pub(super) type FnCreateVad = unsafe extern "C" fn(*const VadModelConfig, f32) -> *const c_void;
pub(super) type FnVadAccept = unsafe extern "C" fn(*const c_void, *const f32, i32);
pub(super) type FnVadEmpty = unsafe extern "C" fn(*const c_void) -> i32;
pub(super) type FnVadFront = unsafe extern "C" fn(*const c_void) -> *const SpeechSegment;
pub(super) type FnDestroySeg = unsafe extern "C" fn(*const SpeechSegment);
