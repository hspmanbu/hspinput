//! 「离线语音」页：配置自建模型仓库地址、拉取/校验/删除 SenseVoiceSmall int8 + Silero VAD 模型并查看运行库状态。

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
    let dir = voice_download::model_dir();
    let (installed, total_bytes) = dir
        .as_deref()
        .map(qingjian_download::voice::installed_summary)
        .unwrap_or((false, 0));
    let runtime_ok = voice_download::runtime_present();

    let mut out = Vec::new();
    out.push(section_title(
        ui,
        theme,
        "离线语音识别（SenseVoiceSmall int8 + Silero VAD）",
    )?);

    let mut rows = vec![toggle_info(
        ui,
        page,
        "启用离线语音入口",
        Some("点击悬浮状态条或打字小猫底部的「语」话筒格开始录音，再次点击结束识别并自动上屏"),
        ("voice", "enabled"),
        cfg.enabled,
        false,
    )?];

    if let Some(edit) = page.settings.fields.get(&FieldId::VoiceModelRepo) {
        let input = TextField::new(edit)
            .placeholder("http://你的服务器IP:18080")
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
                .detail("填写自建模型下载服务地址（优先读取 manifest.json 校验 SHA-256，支持 HTTP/HTTPS）")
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
                .detail("服务端开启鉴权时填写，自动以 Bearer Token 校验，仅加密/本地存放在 .env 中")
                .control(input)
                .build(ui, theme)?,
        );
    }

    let runtime_text = if runtime_ok {
        "已内置 sherpa-onnx-c-api.dll（就绪）"
    } else if cfg!(windows) {
        "未检测到 sherpa-onnx-c-api.dll（请使用 CI 正式安装包）"
    } else {
        "离线语音运行库仅在 Windows 与 Android 打包"
    };
    rows.push(
        SettingRow::new("本地推理运行库")
            .detail(runtime_text)
            .build(ui, theme)?,
    );

    let model_detail = if dl.running {
        dl.progress.clone()
    } else if installed {
        format!(
            "已下载（{} MB）· 包含 model.int8.onnx / tokens.txt / silero_vad.onnx",
            total_bytes / (1024 * 1024)
        )
    } else {
        "尚未下载离线语音模型（约 230 MB）".to_owned()
    };

    let dl_btn = Button::new(if dl.running {
        "下载中…"
    } else if installed {
        "更新 / 校验模型"
    } else {
        "下载模型"
    })
    .primary()
    .disabled(dl.running)
    .build(ui, theme, "voice-download", Message::DownloadVoiceModel)?;

    rows.push(with_notice(
        ui,
        page,
        SettingRow::new("模型文件状态")
            .detail(&model_detail)
            .control(dl_btn),
        "voice",
    )?);

    out.push(group(ui, theme, &rows)?);

    let mut action_btns: Vec<NodeId> = Vec::new();
    let open_btn = Button::new("打开模型目录").build(
        ui,
        theme,
        "voice-open-dir",
        Message::OpenVoiceModelDir,
    )?;
    action_btns.push(open_btn);
    if installed && !dl.running {
        let del_btn = Button::new("删除已下载模型").build(
            ui,
            theme,
            "voice-delete",
            Message::DeleteVoiceModel,
        )?;
        action_btns.push(del_btn);
    }
    let dir_hint = dir
        .map(|p| format!("模型路径：{}", p.display()))
        .unwrap_or_default();
    let hint_node = paragraph(ui, theme, &dir_hint, Some(theme.colors.secondary))?;
    let mut bar_items = vec![hint_node];
    bar_items.extend(action_btns);
    out.push(toolbar(ui, theme, &bar_items)?);

    if let Some(msg) = &dl.last_message {
        out.push(paragraph(ui, theme, msg, Some(theme.colors.secondary))?);
    }

    Ok(out)
}
