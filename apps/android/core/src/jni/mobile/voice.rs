//! 语音面板与语音上屏。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jfloat, jlong, jstring};

use super::with_handle;

/// 长按空格启动语音失败时回退为空格移光标模式（开启 `space_cursor` 时返回 true）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileVoiceHoldFallback<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let entered = with_handle(handle, |h| h.keyboard.voice_hold_fallback()).unwrap_or(false);
    if entered { JNI_TRUE } else { JNI_FALSE }
}

/// 打开全自绘语音输入面板。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOpenVoicePanel<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    holding: jboolean,
    action_label: JString<'local>,
) {
    let label = if action_label.is_null() {
        "完成".to_owned()
    } else {
        env.get_string(&action_label)
            .map(String::from)
            .unwrap_or_else(|_| "完成".to_owned())
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.open_voice_panel(holding == JNI_TRUE, &label);
    });
}

/// 关闭全自绘语音输入面板。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCloseVoicePanel<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.close_voice_panel();
    });
}

/// 推入一帧录音音量（0..1），若语音面板正开着返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobilePushVoiceLevel<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    level: jfloat,
) -> jboolean {
    let changed = with_handle(handle, |h| h.keyboard.push_voice_level(level)).unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}

/// 切换语音面板「正在识别…」态。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetVoiceRecognizing<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    recognizing: jboolean,
) -> jboolean {
    let changed = with_handle(handle, |h| {
        h.keyboard.set_voice_recognizing(recognizing == JNI_TRUE)
    })
    .unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}

/// 语音识别结果经引擎上屏（转繁体并记入历史与统计），返回最终应上屏的文本。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCommitVoice<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    text: JString<'local>,
) -> jstring {
    let Ok(text) = env.get_string(&text).map(String::from) else {
        return std::ptr::null_mut();
    };
    let committed = with_handle(handle, |h| h.keyboard.commit_voice(&text)).unwrap_or(text);
    env.new_string(committed)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// 带三层联动开关的语音上屏（第 2 层同音纠偏 + 第 3 层候选栏纠错芯片）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCommitVoiceWithOptions<
    'local,
>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    text: JString<'local>,
    habit_synergy: jboolean,
    offer_corrections: jboolean,
) -> jstring {
    let Ok(text) = env.get_string(&text).map(String::from) else {
        return std::ptr::null_mut();
    };
    let committed = with_handle(handle, |h| {
        h.keyboard.commit_voice_with_synergy(
            &text,
            habit_synergy == JNI_TRUE,
            offer_corrections == JNI_TRUE,
        )
    })
    .unwrap_or(text);
    env.new_string(committed)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// 导出第 1 层语音解码热词文件（按模型 `tokens.txt` 过滤有效字符）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileExportVoiceHotwords<
    'local,
>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    tokens_path: JString<'local>,
    out_path: JString<'local>,
) -> jboolean {
    let tokens = if tokens_path.is_null() {
        None
    } else {
        env.get_string(&tokens_path)
            .ok()
            .map(String::from)
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from)
    };
    let Ok(out) = env.get_string(&out_path).map(String::from) else {
        return JNI_FALSE;
    };
    let out_path = std::path::Path::new(&out);
    let ok = with_handle(handle, |h| {
        h.keyboard
            .export_voice_hotwords(tokens.as_deref(), out_path)
    })
    .unwrap_or(false);
    if ok { JNI_TRUE } else { JNI_FALSE }
}
