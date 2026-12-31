//! 吃键判定与按音节首字母跳光标的纯逻辑（与 `ITfKeyEventSink` 解耦，便于单测）。

use qingjian_platform::protocol::KeyEvent;

use crate::com::key::event::{digit_key, is_edit, is_letter, is_mode_letter, is_nav};

/// 这个键是不是组句中要预问 Server 的按音节首字母跳光标键（纯 `Ctrl + 字母`，且不是已配的显式组合键）。
pub(super) fn should_preflight_syllable_jump(
    event: &KeyEvent,
    input: &qingjian_platform::protocol::InputSettings,
) -> bool {
    if !input.syllable_jump || !is_letter(event.virtual_key) {
        return false;
    }
    let m = event.modifiers;
    if !(m.ctrl && !m.alt && !m.win && !m.shift && !m.vietnamese_mode) {
        return false;
    }
    ![
        input.predict,
        input.single_chars,
        input.next_word,
        input.delete_syllable,
        input.cancel_composition,
        input.pronounce,
    ]
    .into_iter()
    .flatten()
    .any(|combo| combo.matches(event))
}

/// 这个键吃不吃（[`super::TextService_Impl::would_eat`] 的纯逻辑，便于单测）。
///
/// - 翻译评审中一律吃，交给 Server 定接受 / 取消；
/// - 带 Ctrl / Alt / Win：只有组句中的「修饰键 + 数字」（译词 / 删候选）与纯 `Ctrl + ← / → / Backspace`（按音节移/删光标）吃，
///   其余归应用（翻译选中文字走保留键，按音节首字母跳光标走 `preflight_syllable_jump`）；
/// - 没在组句时 Caps 亮着、或英文模式而这个应用不给英文候选（`english_candidates`）：字母归应用。
///   Server 对它们本来就只是原样上屏，吃了反而让应用收不到按键——Photoshop 画布上的 W / H / V 快捷键就这样失灵；
/// - 字母只有「中文模式、没在组句、按住 Shift 的大写」归应用，其中 V / U / I 仍吃：双拼下是表达式 / 问字入口。
///   `[general] shift_letter = "compose"`（Server 经 [`InputSettings`](qingjian_platform::protocol::InputSettings) 下发）时这种大写也吃：送去 Core 起一段组句，
///   `⇧C` 接 `pan` 才能出「C盘」；组句一开始，后面的 Shift 字母本来就被 `composing` 兜住；
/// - 组句中功能键 / 方向键 / 可打印字符都吃；
/// - 没在组句时数字 / 标点也先「测吃」送去转全角（中英各有一份开关），Server 不转的回 Passthrough 再放行；`?` 是问字前缀。
pub(super) fn eats_key(
    event: &KeyEvent,
    composing: bool,
    translating: bool,
    shift_letter_compose: bool,
    english_candidates: bool,
) -> bool {
    if translating {
        return true;
    }
    let modifiers = event.modifiers;
    if modifiers.has_command_key() {
        if !composing {
            return false;
        }
        if digit_key(event.virtual_key) {
            return true;
        }
        // 纯 Ctrl + ← / → / Backspace：按音节移光标或删前一个音节。
        // 纯 Ctrl + 字母另走 `preflight_syllable_jump`，未匹配到音节时在 Test 阶段直接放行给应用。
        let ctrl_only = modifiers.ctrl
            && !modifiers.alt
            && !modifiers.win
            && !modifiers.shift
            && !modifiers.vietnamese_mode;
        if ctrl_only && matches!(event.virtual_key, 0x08 | 0x25 | 0x27) {
            return true;
        }
        return false;
    }
    let vk = event.virtual_key;
    if is_letter(vk) {
        if modifiers.vietnamese_mode {
            return true;
        }
        if !composing && (modifiers.caps || (modifiers.english_mode && !english_candidates)) {
            return false;
        }
        return modifiers.caps
            || modifiers.english_mode
            || !modifiers.shift
            || composing
            || shift_letter_compose
            || is_mode_letter(vk);
    }
    if composing {
        return is_edit(vk) || is_nav(vk) || event.character.is_some_and(|c| !c.is_control());
    }
    if modifiers.vietnamese_mode {
        return is_edit(vk) || event.character.is_some_and(|c| !c.is_control());
    }
    event
        .character
        .is_some_and(|c| c.is_ascii_punctuation() || c.is_ascii_digit())
}
