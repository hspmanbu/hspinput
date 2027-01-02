//! 候选无限流式续载：初始仅画前 60 条，横向/纵向滑动接近尾部时自动追加下一批，不再展示手动翻页栏。

use std::collections::HashSet;

use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::panel::ActivePanel;
use crate::session::InputSession;
use crate::{KeyAction, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{find_key_center, tap_at};

/// 有 `count` 个字读 bi 的引擎。
fn engine(count: u32) -> Engine {
    let lines: String = (0..count)
        .map(|i| {
            let ch = char::from_u32(0x4E00 + i).unwrap();
            format!("{ch}\tbi\t{}\n", 2000 - i)
        })
        .collect();
    Engine::new(Dictionary::parse(&lines).unwrap())
}

/// 打了 `bi` 的会话。
fn session(count: u32) -> InputSession {
    let mut session = InputSession::new(engine(count));
    let _ = session.push_letter('b', false);
    let _ = session.push_letter('i', false);
    session
}

fn words(session: &InputSession) -> Vec<String> {
    session
        .candidates()
        .iter()
        .map(|c| c.word.clone())
        .collect()
}

#[test]
fn streaming_load_more_reaches_every_char_without_duplicates() {
    let mut session = session(700);
    assert_eq!(words(&session).len(), 60);
    while session.load_more_candidates() {}
    let all = words(&session);
    assert_eq!(all.len(), 700);
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), 700);
    assert!(!session.has_more_candidates());
}

#[test]
fn pager_bar_is_never_shown() {
    let mut session = session(130);
    assert!(session.candidate_batch().is_none());
    assert!(session.has_more_candidates());
    assert!(session.load_more_candidates());
    assert!(session.candidate_batch().is_none());
}

#[test]
fn selecting_in_streamed_tail_commits_the_shown_word() {
    let mut session = session(130);
    assert!(session.load_more_candidates());
    let shown = words(&session)[61].clone();
    assert_eq!(
        session.select_candidate(61),
        vec![ShellCommand::CommitText(shown)]
    );
    assert!(!session.is_composing());
}

#[test]
fn typing_or_resetting_shrinks_back_to_first_window() {
    let mut session = session(130);
    let first = words(&session);
    assert!(session.load_more_candidates());
    assert_eq!(words(&session).len(), 120);
    assert!(session.reset_candidate_batch());
    assert_eq!(words(&session), first);

    assert!(session.load_more_candidates());
    let _ = session.push_letter('a', false);
    assert!(words(&session).len() <= 60);
}

#[test]
fn candidate_grid_auto_loads_more_near_bottom_without_pager_buttons() {
    let mut keyboard =
        MobileKeyboard::from_engine(engine(130), SurfaceMetrics::default(), false).unwrap();
    for (id, letter) in [(1, 'b'), (2, 'i')] {
        let (x, y) = find_key_center(
            &keyboard,
            |action| matches!(action, KeyAction::Letter { ch, .. } if *ch == letter),
        );
        let _ = tap_at(&mut keyboard, id, x, y, id * 100);
    }
    let first = words(keyboard.session());
    assert_eq!(first.len(), 60);

    keyboard.set_panel(ActivePanel::CandidateGrid {
        scroll_y: 0.0,
        max_scroll_y: 0.0,
    });
    let _ = keyboard.render();
    let nodes = keyboard.accessibility_nodes();
    assert!(nodes.iter().all(|node| node.label != "上一批"));
    assert!(nodes.iter().all(|node| node.label != "下一批"));

    // 滚动到当前底部附近时自动续载下一批
    let ActivePanel::CandidateGrid { max_scroll_y, .. } = *keyboard.active_panel() else {
        panic!("expected candidate grid");
    };
    keyboard.set_panel(ActivePanel::CandidateGrid {
        scroll_y: max_scroll_y,
        max_scroll_y,
    });
    assert!(keyboard.maybe_load_more_grid_candidates());
    assert_eq!(words(keyboard.session()).len(), 120);

    keyboard.close_panel();
    assert_eq!(words(keyboard.session()), first);
}
