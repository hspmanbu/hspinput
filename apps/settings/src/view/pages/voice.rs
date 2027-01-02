//! 「离线语音」页：配置自建模型仓库地址、拉取服务端多套离线模型预设、按需下载/校验/切换与删除。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, RenderError, SettingRow, TextField, Ui, group, paragraph, section_title, toolbar,
};

use crate::jobs::voice_download;
use crate::message::{FieldId, Message};
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::toggle_info;

pub fn voice(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let cfg = &page.settings.config.voice;
    let dl = page.settings.voice_job.snapshot();
    let root = voice_download::models_root();
    let runtime_ok = voice_download::runtime_present();

    let mut out = Vec::new();
    out.push(section_title(ui, theme, "离线语音识别（多模型预设）")?);

    let mut rows = vec![
        toggle_info(
            ui,
            page,
            "启用离线语音入口",
            Some(
                "点击悬浮状态条或打字小猫底部的「语」话筒格开始录音，支持实时流式上屏，再点一次结束",
            ),
            ("voice", "enabled"),
            cfg.enabled,
            false,
        )?,
        toggle_info(
            ui,
            page,
            "联动个人词库与输入习惯",
            Some("Zipformer 解码期热词偏置 + 全模型识别后同音习惯纠偏（与 WebDAV 习惯互通）"),
            ("voice", "habit_synergy"),
            cfg.habit_synergy,
            false,
        )?,
        toggle_info(
            ui,
            page,
            "语音后同音候选纠错条",
            Some(
                "存在可疑同音词或自动纠偏时在光标处弹出 1–5 项纠错，支持鼠标点击或按数字键 1–5 替换并反哺学习",
            ),
            ("voice", "post_correction_bar"),
            cfg.post_correction_bar,
            false,
        )?,
    ];

    if let Some(edit) = page.settings.fields.get(&FieldId::VoiceModelRepo) {
        let input = TextField::new(edit)
            .placeholder("http://你的服务器IP:18080/m/dl")
            .width(260.0)
            .build(
                ui,
                theme,
                ("field", FieldId::VoiceModelRepo),
                |e| Message::Edit(FieldId::VoiceModelRepo, e),
                Some(Message::Commit(FieldId::VoiceModelRepo)),
                Some(Message::Cancel(FieldId::VoiceModelRepo)),
            )?;
        rows.push(
            SettingRow::new("模型仓库地址")
                .detail(
                    "填写自建模型下载服务地址（自动读取 catalog.json 多模型清单与 SHA-256 校验）",
                )
                .control(input)
                .build(ui, theme)?,
        );
    }

    if let Some(edit) = page.settings.fields.get(&FieldId::VoiceToken) {
        let has_token = crate::jobs::webdav_sync::has_secret(
            page.settings.config_path(),
            crate::jobs::voice_download::ENV_VOICE_TOKEN,
        );
        let input = TextField::new(edit)
            .placeholder(if has_token {
                "已保存（留空按回车可清除）"
            } else {
                "可选，对应服务端 HSPINPUT_DOWNLOAD_TOKEN"
            })
            .secret(true)
            .width(260.0)
            .build(
                ui,
                theme,
                ("field", FieldId::VoiceToken),
                |e| Message::Edit(FieldId::VoiceToken, e),
                Some(Message::Commit(FieldId::VoiceToken)),
                Some(Message::Cancel(FieldId::VoiceToken)),
            )?;
        rows.push(
            SettingRow::new("下载口令（选填）")
                .detail("服务端开启鉴权时填写，自动以 Bearer Token 校验，仅存放在本机 .env 中")
                .control(input)
                .build(ui, theme)?,
        );
    }

    let runtime_text = if runtime_ok {
        "已内置 sherpa-onnx-c-api.dll（支持改良伪流式 + 真流式 + 标点）"
    } else if cfg!(windows) {
        "未检测到 sherpa-onnx-c-api.dll（请使用 CI 正式安装包）"
    } else {
        "离线语音运行库仅在 Windows 与 Android 打包"
    };
    let refresh_btn = Button::new(if dl.running {
        "任务进行中…"
    } else {
        "刷新仓库列表"
    })
    .disabled(dl.running)
    .build(ui, theme, "voice-refresh", Message::RefreshVoiceCatalog)?;
    rows.push(with_notice(
        ui,
        page,
        SettingRow::new("本地推理运行库")
            .detail(runtime_text)
            .control(refresh_btn),
        "voice",
    )?);

    out.push(group(ui, theme, &rows)?);

    if dl.running && !dl.progress.is_empty() {
        out.push(paragraph(
            ui,
            theme,
            &dl.progress,
            Some(theme.colors.accent),
        )?);
    } else if let Some(msg) = &dl.last_message {
        out.push(paragraph(ui, theme, msg, Some(theme.colors.secondary))?);
    }

    // 服务端可选离线模型组合列表
    out.push(section_title(
        ui,
        theme,
        "可选离线模型组合（按需下载与切换）",
    )?);
    let mut preset_rows = Vec::new();
    for preset in &dl.catalog.presets {
        let (installed, local_bytes) = root
            .as_deref()
            .map(|r| qingjian_download::voice::preset_installed_summary(r, preset))
            .unwrap_or((false, 0));
        let is_active = cfg.model_preset == preset.id;
        let is_this_dl = dl.running && dl.active_preset_id.as_deref() == Some(preset.id.as_str());
        let (need_bytes, reused_punct) = if installed {
            (0, 0)
        } else {
            root.as_deref()
                .map(|r| qingjian_download::voice::preset_download_plan(r, preset))
                .unwrap_or((preset.total_bytes, 0))
        };
        let size_note = if installed && local_bytes > 0 {
            format!("{} MB", local_bytes / (1024 * 1024))
        } else if reused_punct > 0 {
            format!(
                "需下 {} MB · 已复用共享标点 {} MB",
                need_bytes / (1024 * 1024),
                reused_punct / (1024 * 1024)
            )
        } else {
            format!("{} MB", preset.total_bytes / (1024 * 1024))
        };
        let status_prefix = if is_this_dl {
            "下载中…"
        } else if installed && is_active {
            "当前使用"
        } else if installed {
            "已下载"
        } else {
            "未下载"
        };
        let title = if preset.tag.is_empty() {
            preset.name.clone()
        } else {
            format!("{} · {}", preset.name, preset.tag)
        };
        let detail = format!("[{status_prefix} · {size_note}] {}", preset.description);

        let mut btns: Vec<NodeId> = Vec::new();
        if installed {
            let use_btn = if is_active {
                Button::new("当前使用").disabled(true).build(
                    ui,
                    theme,
                    ("voice-use", preset.id.as_str()),
                    Message::SelectVoicePreset(preset.id.clone()),
                )?
            } else {
                Button::new("启用").primary().build(
                    ui,
                    theme,
                    ("voice-use", preset.id.as_str()),
                    Message::SelectVoicePreset(preset.id.clone()),
                )?
            };
            btns.push(use_btn);
            let verify_btn = Button::new("校验").disabled(dl.running).build(
                ui,
                theme,
                ("voice-dl", preset.id.as_str()),
                Message::DownloadVoicePreset(preset.id.clone()),
            )?;
            btns.push(verify_btn);
            let del_btn = Button::new("删除").disabled(dl.running).build(
                ui,
                theme,
                ("voice-del", preset.id.as_str()),
                Message::DeleteVoicePreset(preset.id.clone()),
            )?;
            btns.push(del_btn);
        } else {
            let dl_btn = Button::new(if is_this_dl { "下载中…" } else { "下载" })
                .primary()
                .disabled(dl.running)
                .build(
                    ui,
                    theme,
                    ("voice-dl", preset.id.as_str()),
                    Message::DownloadVoicePreset(preset.id.clone()),
                )?;
            btns.push(dl_btn);
        }
        let controls = toolbar(ui, theme, &btns)?;
        preset_rows.push(
            SettingRow::new(&title)
                .detail(&detail)
                .control(controls)
                .build(ui, theme)?,
        );
    }
    out.push(group(ui, theme, &preset_rows)?);

    let open_btn = Button::new("打开模型目录").build(
        ui,
        theme,
        "voice-open-dir",
        Message::OpenVoiceModelDir,
    )?;
    let dir_hint = root
        .map(|p| {
            format!(
                "模型目录：{}（3 套真流式共用标点模型，不重复下载）",
                p.display()
            )
        })
        .unwrap_or_default();
    let hint_node = paragraph(ui, theme, &dir_hint, Some(theme.colors.secondary))?;
    out.push(toolbar(ui, theme, &[hint_node, open_btn])?);

    Ok(out)
}
