//! 数字键盘式布局（九宫格、笔画）共用的底排：符号、数字、地球键、空格、中英、回车。

use crate::layout::build::key_spec::KeySpec;
use crate::layout::{KeyAction, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

pub(super) fn pad_bottom_row(metrics: &SurfaceMetrics, spec: &LayoutSpec) -> Vec<KeySpec> {
    let mut row = Vec::with_capacity(6);
    let sym_w = if metrics.needs_globe_key { 1.35 } else { 1.50 };
    let num_w = if metrics.needs_globe_key { 1.25 } else { 1.45 };
    let globe_w = if metrics.needs_globe_key { 1.05 } else { 0.0 };
    let lang_w = if metrics.needs_globe_key { 1.30 } else { 1.45 };
    let return_w = if metrics.needs_globe_key { 1.90 } else { 1.95 };
    let space_w = (10.0f32 - sym_w - num_w - globe_w - lang_w - return_w).max(2.6);

    row.push(KeySpec::simple(
        "符",
        None,
        sym_w,
        KeyStyle::Function,
        false,
        KeyAction::OpenSymbolsPanel,
    ));
    row.push(KeySpec::simple(
        "123",
        None,
        num_w,
        KeyStyle::Function,
        false,
        KeyAction::SwitchMode(KeyboardMode::Numeric),
    ));
    if metrics.needs_globe_key {
        row.push(KeySpec::simple(
            "🌐",
            None,
            globe_w,
            KeyStyle::Function,
            false,
            KeyAction::Globe,
        ));
    }
    row.push(KeySpec::simple(
        "H输入",
        None,
        space_w,
        KeyStyle::Normal,
        false,
        KeyAction::Space,
    ));
    row.push(KeySpec::simple(
        spec.language_key_label(),
        spec.language_key_hint(),
        lang_w,
        KeyStyle::Function,
        false,
        KeyAction::ToggleLanguage,
    ));
    row.push(KeySpec::simple(
        &spec.return_label,
        None,
        return_w,
        KeyStyle::Brand,
        false,
        KeyAction::Return,
    ));
    row
}
