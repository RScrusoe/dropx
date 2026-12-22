mod cli;
mod icons;
mod state;
mod theme;
mod views;

#[cfg(test)]
mod e2e;

use rune::{AppSpec, Key, KeyEvent, Tx};
use state::{Action, State, Tab};

fn scene_history(s: &mut State) {
    s.tab = Tab::History;
}
fn scene_clipboard(s: &mut State) {
    s.tab = Tab::Clipboard;
    s.clipboard_recent = vec![
        (
            std::path::PathBuf::from("/tmp/from-phone.txt"),
            "https://example.com/a-link-the-phone-sent\n\nand a second line of text".into(),
        ),
        (
            std::path::PathBuf::from("/tmp/shopping list.txt"),
            "milk, eggs, bread".into(),
        ),
        (
            std::path::PathBuf::from("/tmp/read-later.md"),
            "read https://example.org/post later".into(),
        ),
    ];
    s.clipboard_in = s.clipboard_recent.first().cloned();
    s.clipboard_out_recent = vec![
        (
            std::path::PathBuf::from("/tmp/sent-link.txt"),
            "https://example.com/sent-earlier".into(),
        ),
        (
            std::path::PathBuf::from("/tmp/code-snippet.txt"),
            "cargo test --workspace".into(),
        ),
    ];
}
fn scene_settings(s: &mut State) {
    s.tab = Tab::Settings;
}
fn scene_qr(s: &mut State) {
    s.status = dropx_core::ServerStatus::Running(dropx_core::ServerState {
        pid: 0,
        port: 3923,
        folders: s.config.folders.clone(),
        idle_minutes: s.config.idle_minutes,
        password: false,
        started: 0,
    });
    s.show_qr = true;
}
fn scene_folder_error(s: &mut State) {
    s.entries.clear();
    s.folder_error = Some(
        "Cannot read this folder: Permission denied (os error 13) · /Users/rahul/Photos".into(),
    );
}
fn scene_menu_file(s: &mut State) {
    let text = s.entries.iter().find(|e| {
        !e.is_dir
            && matches!(
                std::path::Path::new(&e.name)
                    .extension()
                    .and_then(|x| x.to_str()),
                Some("txt" | "md" | "sh" | "py" | "rs" | "json")
            )
    });
    if let Some(entry) = text {
        s.menu = Some(state::Menu {
            x: 380.0,
            y: 340.0,
            target: state::MenuTarget::File(entry.path.clone()),
        });
    }
}
fn scene_search_all(s: &mut State) {
    s.search = rune::TextEdit::new("friends");
    s.search_all = true;
}
fn scene_keys(s: &mut State) {
    s.show_keys = true;
}
fn scene_preview(s: &mut State) {
    s.preview = Some(state::Preview {
        name: "notes-from-phone.txt".into(),
        path: std::path::PathBuf::from("/tmp/notes-from-phone.txt"),
        text: "hello from the phone\nhttps://example.com\n\nline 4\nline 5\nline 6".into(),
    });
}
fn light(s: &mut State) {
    s.theme = theme::Theme::new(false);
}
fn scene_light(s: &mut State) {
    light(s);
}
fn scene_light_settings(s: &mut State) {
    scene_settings(s);
    light(s);
}
fn scene_light_qr(s: &mut State) {
    scene_qr(s);
    light(s);
}
fn scene_light_menu(s: &mut State) {
    scene_menu(s);
    light(s);
}
fn scene_menu(s: &mut State) {
    let folder = s.config.primary_folder();
    s.menu = Some(state::Menu {
        x: 180.0,
        y: 230.0,
        target: state::MenuTarget::Folder(folder),
    });
}
fn scene_select(s: &mut State) {
    s.select_mode = true;
    for e in &s.entries {
        s.selected.insert(e.path.clone());
    }
}

fn main() {
    if cli::run() {
        return;
    }
    rune::prewarm_gpu();
    let spec = AppSpec::<State> {
        min_size: Some(theme::layout::MIN_WINDOW),
        scenes: &[
            ("history", scene_history),
            ("clipboard", scene_clipboard),
            ("settings", scene_settings),
            ("qr", scene_qr),
            ("select", scene_select),
            ("menu", scene_menu),
            ("menu-file", scene_menu_file),
            ("folder-error", scene_folder_error),
            ("preview", scene_preview),
            ("keys", scene_keys),
            ("search-all", scene_search_all),
            ("light", scene_light),
            ("light-settings", scene_light_settings),
            ("light-qr", scene_light_qr),
            ("light-menu", scene_light_menu),
        ],
        poll: Some(poll),
        on_key: Some(on_key),
        setup: Some(State::setup),
        ..AppSpec::new("dropx", theme::layout::WINDOW, State::init, views::view)
    };
    rune::App::new(spec)
        .chrome(rune::Chrome {
            full_size_content: false,
            ..rune::Chrome::DEFAULT
        })
        .run();
}

fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    s.apply(Action::Tick(now), tx);
    s.sync_title(tx);
    s.take_changed()
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let cmd = ev.mods.primary();
    match (&ev.key, cmd) {
        (Key::Command('r'), _) => s.apply(Action::Refresh, tx),
        (Key::Command('s'), _) => s.apply(Action::ToggleServer, tx),
        (Key::Command('k'), _) => s.apply(Action::ShowQr(true), tx),
        (Key::Command('d'), _) => s.apply(Action::ToggleTheme, tx),
        (Key::Command('a'), _) => s.apply(Action::SelectAll, tx),
        (Key::Command('o'), _) => {
            let dir = s.dir.clone();
            s.apply(Action::Open(dir), tx);
        }
        (Key::Command(','), _) => s.apply(Action::SetTab(state::Tab::Settings), tx),
        (Key::Command('q'), _) => tx.quit(),
        (Key::Command('c'), _) => {
            if s.selected.is_empty() {
                s.apply(Action::CopyUrl, tx);
            } else {
                let mut paths: Vec<String> =
                    s.selected.iter().map(|p| p.display().to_string()).collect();
                paths.sort();
                tx.copy(paths.join("\n"));
                s.toast("Path copied", state::Tone::Success);
            }
        }
        (Key::Delete | Key::Backspace, false) if s.select_mode => {
            s.apply(Action::TrashSelected, tx)
        }
        (Key::Command('f'), _) => {
            s.apply(Action::SetTab(state::Tab::Files), tx);
            s.search = rune::TextEdit::new("");
        }
        (Key::Text(t), _) if t == "?" => s.apply(Action::ShowKeys(true), tx),
        (Key::Escape, _) => {
            if s.show_keys {
                s.apply(Action::ShowKeys(false), tx);
            } else if s.menu.is_some() {
                s.menu = None;
            } else if s.preview.is_some() {
                s.apply(Action::ClosePreview, tx);
            } else if s.show_qr {
                s.apply(Action::ShowQr(false), tx);
            } else if s.select_mode {
                s.apply(Action::ToggleSelectMode, tx);
            } else {
                return false;
            }
        }
        _ => return false,
    }
    true
}
