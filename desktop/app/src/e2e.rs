//! Headless end-to-end checks: real key presses and clicks on the real view.

use std::path::PathBuf;

use dropx_core::{Config, Paths, ServerState, ServerStatus};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::state::{State, Tab};
use crate::views;

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let dir =
            std::env::temp_dir().join(format!("dropx-e2e-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn app(name: &str) -> (Runtime<State>, PathBuf, Temp) {
    let temp = Temp::new(name);
    let paths = Paths {
        home: temp.0.join("home"),
    };
    paths.ensure().unwrap();
    let shared = temp.0.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    Config {
        folders: vec![shared.clone()],
        ..Config::default()
    }
    .save(&paths)
    .unwrap();
    let rt = Runtime::new(
        State::at(paths),
        views::view,
        (1080.0, 720.0),
        Env::new(true, 1.0),
    );
    (rt, shared, temp)
}

fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.1);
}

#[test]
fn dropping_a_file_puts_it_in_the_shared_folder() {
    let (mut rt, shared, temp) = app("drop");
    rt.frame(0.0);
    let src = temp.0.join("hello.txt");
    std::fs::write(&src, "hello from the Mac").unwrap();
    let at = rt
        .find("drop-zone")
        .expect("the drop zone is on the Files tab");
    rt.drop_files(vec![src], Some(at));
    rt.frame(0.2);
    assert_eq!(
        std::fs::read_to_string(shared.join("hello.txt")).unwrap(),
        "hello from the Mac"
    );
}

#[test]
fn the_clipboard_tab_sends_text_to_the_phone() {
    let (mut rt, shared, _temp) = app("clip");
    rt.frame(0.0);
    click(&mut rt, "nav-Clipboard");
    rt.state.clipboard_out = TextEdit::new("a link from the Mac");
    click(&mut rt, "clip-send");
    let published = rt.state.paths.info_dir().join("clip.txt");
    assert_eq!(
        std::fs::read_to_string(&published).unwrap(),
        "a link from the Mac"
    );
    let visible: Vec<_> = std::fs::read_dir(&shared)
        .unwrap()
        .filter_map(std::result::Result::ok)
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .collect();
    assert!(visible.is_empty(), "nothing is added to the shared folder");
}

#[test]
fn cmd_k_opens_the_qr_and_escape_closes_it() {
    let (mut rt, _, _temp) = app("qr");
    rt.on_key = Some(crate::on_key);
    rt.frame(0.0);
    assert!(rt.find("qr-overlay").is_none());
    rt.key(KeyEvent {
        key: Key::Command('k'),
        mods: Mods::default(),
    });
    rt.frame(0.1);
    assert!(rt.find("qr-overlay").is_some(), "the QR sheet is up");
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.2);
    assert!(
        rt.find("qr-overlay").is_none(),
        "Escape dismisses the sheet"
    );
}

#[test]
fn clicking_outside_the_qr_sheet_closes_it() {
    let (mut rt, _, _temp) = app("qr-outside");
    rt.on_key = Some(crate::on_key);
    rt.frame(0.0);
    rt.key(KeyEvent {
        key: Key::Command('k'),
        mods: Mods::default(),
    });
    rt.frame(0.1);
    assert!(rt.find("qr-overlay").is_some(), "the QR sheet is up");
    rt.pointer_down(10.0, 10.0);
    rt.pointer_up(10.0, 10.0);
    rt.frame(0.2);
    assert!(
        !rt.state.show_qr,
        "a press on the scrim dismisses the sheet"
    );
    assert!(rt.find("qr-overlay").is_none());
}

#[test]
fn question_mark_opens_the_shortcut_sheet_and_escape_closes_it() {
    let (mut rt, _, _temp) = app("keys");
    rt.on_key = Some(crate::on_key);
    rt.frame(0.0);
    rt.key(KeyEvent {
        key: Key::Text("?".into()),
        mods: Mods::default(),
    });
    rt.frame(0.1);
    assert!(rt.find("keys-overlay").is_some(), "? opens the sheet");
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.2);
    assert!(rt.find("keys-overlay").is_none(), "Escape closes it");
}

#[test]
fn right_clicking_a_file_opens_its_menu() {
    let (mut rt, shared, _temp) = app("menu");
    std::fs::write(shared.join("one.txt"), "1").unwrap();
    rt.on_key = Some(crate::on_key);
    rt.frame(0.0);
    click(&mut rt, "files-refresh");
    let (x, y) = rt.find("file-one.txt").expect("the file row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.1);
    assert!(
        rt.find("menu-surface").is_some(),
        "right-click opens the menu"
    );
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.2);
    assert!(rt.find("menu-surface").is_none(), "Escape closes it");
}

#[test]
fn a_text_file_can_be_previewed_from_its_menu() {
    let (mut rt, shared, _temp) = app("preview");
    std::fs::write(shared.join("notes.txt"), "hello from the phone").unwrap();
    rt.frame(0.0);
    click(&mut rt, "files-refresh");
    let (x, y) = rt.find("file-notes.txt").expect("the file row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.1);
    click(&mut rt, "menu-item-1");
    let preview = rt.state.preview.as_ref().expect("the preview sheet");
    assert_eq!(preview.name, "notes.txt");
    assert_eq!(preview.text, "hello from the phone");
    assert!(rt.find("preview-overlay").is_some());
}

#[test]
fn a_text_file_can_be_sent_to_the_phone_clipboard() {
    let (mut rt, shared, _temp) = app("send-text");
    std::fs::write(shared.join("link.txt"), "https://example.com/x").unwrap();
    rt.frame(0.0);
    click(&mut rt, "files-refresh");
    let (x, y) = rt.find("file-link.txt").expect("the file row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.1);
    click(&mut rt, "menu-item-2");
    assert_eq!(
        std::fs::read_to_string(rt.state.paths.info_dir().join("clip.txt")).unwrap(),
        "https://example.com/x"
    );
}

#[test]
fn selecting_rows_toggles_and_select_mode_clears_them() {
    let (mut rt, shared, _temp) = app("select");
    std::fs::write(shared.join("one.txt"), "1").unwrap();
    std::fs::write(shared.join("two.txt"), "22").unwrap();
    rt.frame(0.0);
    click(&mut rt, "files-refresh");
    click(&mut rt, "files-select");
    click(&mut rt, "file-one.txt");
    assert_eq!(rt.state.selected.len(), 1);
    click(&mut rt, "file-two.txt");
    assert_eq!(rt.state.selected.len(), 2);
    click(&mut rt, "files-select");
    assert!(
        rt.state.selected.is_empty(),
        "leaving select mode clears the selection"
    );
}

#[test]
fn switching_to_history_keeps_the_tab_and_shows_the_empty_state() {
    let (mut rt, _, _temp) = app("tabs");
    rt.frame(0.0);
    click(&mut rt, "nav-History");
    assert_eq!(rt.state.tab, Tab::History);
    assert!(rt.find("history").is_some());
}

#[test]
fn a_running_server_repaints_only_when_the_tick_finds_something() {
    let (mut rt, shared, _temp) = app("poll");
    rt.poll = Some(crate::poll);
    rt.state.status = ServerStatus::Running(ServerState {
        pid: 0,
        port: 3923,
        folders: Vec::new(),
        idle_minutes: 0,
        password: false,
        started: 0,
    });
    rt.frame(0.0);
    let base = rt.stats.commits;
    for _ in 0..5 {
        rt.frame(0.1);
    }
    assert_eq!(
        rt.stats.commits, base,
        "frames between ticks rebuild nothing"
    );
    rt.frame(0.6);
    assert_eq!(rt.stats.commits, base, "an idle tick rebuilds nothing");
    std::fs::write(shared.join("late.txt"), "x").unwrap();
    rt.frame(1.1);
    assert!(rt.stats.commits > base, "a file arriving updates the view");
}
