//! Every visual piece. Views read state and return elements; no IO happens here.

use std::path::Path;

use rune::{Cx, DragItem, El, FileDialogOptions, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::icons::{self, glyph};
use crate::state::{Action, State, Tab, Tone, epoch_now};
use crate::theme::{countdown, human_time, layout};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = s.theme;
    cx.reduced_motion(false);
    let body = match s.tab {
        Tab::Files => files(s),
        Tab::History => history(s),
        Tab::Clipboard => clipboard(s),
        Tab::Settings => settings(s),
    };
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(header(s))
        .child(
            row()
                .key("body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(sidebar(s))
                .child(main(s, body)),
        )
        .child(footer(s));
    if s.show_qr {
        root = root.child(qr_overlay(s));
    }
    root
}

fn main(_s: &State, body: El) -> El {
    col()
        .key("main")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .padding(layout::PAD)
        .gap(layout::GAP)
        .child(body)
}

// ---------------------------------------------------------------- header

fn header(s: &State) -> El {
    let t = s.theme;
    let running = s.is_running();
    let (dot, label) = if running {
        (t.success, "Sharing")
    } else {
        (t.control_off, "Not sharing")
    };
    let pill = row()
        .key("status-pill")
        .role("button")
        .label("Server status")
        .h(28.0)
        .px(10.0)
        .gap(7.0)
        .center_y()
        .radius(14.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .hover(t.hover)
        .focusable(true)
        .child(el().size(7.0, 7.0).radius(4.0).fill(dot))
        .child(text(label).font(t.small_medium()).color(t.text))
        .on_press_tx(|s: &mut State, tx: &mut Tx| s.apply(Action::ToggleServer, tx));

    let address = if running {
        text(s.address()).font(t.mono()).color(t.text_secondary)
    } else {
        text("Start the server to get an address for your phone")
            .font(t.small())
            .color(t.text_muted)
    };

    let mut actions = row().gap(6.0).center_y();
    if running {
        actions = actions
            .child(button(
                s,
                "header-copy",
                "Copy",
                Action::CopyUrl,
                Kind::Ghost,
            ))
            .child(button(
                s,
                "header-qr",
                "QR",
                Action::ShowQr(true),
                Kind::Ghost,
            ))
            .child(button(
                s,
                "header-web",
                "Open",
                Action::OpenWeb,
                Kind::Ghost,
            ))
            .child(button(
                s,
                "header-stop",
                "Stop",
                Action::StopServer,
                Kind::Secondary,
            ));
    } else {
        actions = actions.child(button(
            s,
            "header-start",
            "Share",
            Action::StartServer,
            Kind::Primary,
        ));
    }

    row()
        .key("header")
        .w_full()
        .h(layout::HEADER)
        .px(layout::PAD)
        .gap(12.0)
        .center_y()
        .fill(t.surface)
        .child(
            row().gap(8.0).center_y().child(
                el().size(22.0, 22.0)
                    .radius(7.0)
                    .fill(t.accent)
                    .child(text("d").font(t.title()).color(t.accent_text).center()),
            ),
        )
        .child(text("dropx").font(t.title()).color(t.text))
        .child(pill)
        .child(address)
        .child(el().grow(1.0))
        .child(actions)
}

// ---------------------------------------------------------------- sidebar

fn sidebar(s: &State) -> El {
    let t = s.theme;
    let mut nav = col().gap(2.0);
    for tab in [Tab::Files, Tab::History, Tab::Clipboard, Tab::Settings] {
        let active = s.tab == tab;
        nav = nav.child(
            row()
                .key(format!("nav-{}", tab.title()))
                .role("button")
                .label(tab.title())
                .h(34.0)
                .px(10.0)
                .gap(9.0)
                .center_y()
                .radius(8.0)
                .fill(if active {
                    t.selection
                } else {
                    t.surface.alpha(0.0)
                })
                .hover(if active { t.selection } else { t.hover })
                .focusable(true)
                .child(glyph(
                    tab_icon(tab),
                    15.0,
                    if active { t.accent } else { t.text_secondary },
                ))
                .child(
                    text(tab.title())
                        .font(if active { t.body_medium() } else { t.body() })
                        .color(if active { t.text } else { t.text_secondary }),
                )
                .on_press_tx(move |s: &mut State, tx: &mut Tx| s.apply(Action::SetTab(tab), tx)),
        );
    }

    let mut folders = col().gap(4.0);
    for folder in &s.config.folders {
        let active = *folder == s.dir || s.dir.starts_with(folder);
        let path = folder.clone();
        folders = folders.child(
            row()
                .key(format!("folder-{}", folder.display()))
                .h(28.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(7.0)
                .fill(if active {
                    t.selection
                } else {
                    t.surface.alpha(0.0)
                })
                .hover(t.hover)
                .child(glyph(
                    &icons::FOLDER,
                    13.0,
                    if active { t.accent } else { t.text_muted },
                ))
                .child(text(short_path(folder)).font(t.small()).color(if active {
                    t.text
                } else {
                    t.text_secondary
                }))
                .on_press_tx(move |s: &mut State, tx: &mut Tx| {
                    s.apply(Action::SwitchFolder(path.clone()), tx)
                }),
        );
    }

    col()
        .key("sidebar")
        .w(layout::SIDEBAR)
        .h_full()
        .padding(12.0)
        .gap(14.0)
        .fill(s.theme.surface)
        .child(nav)
        .child(divider(s))
        .child(section_label(s, "Shared folders"))
        .child(folders)
        .child(
            row()
                .key("add-folder")
                .role("button")
                .label("Add a folder")
                .h(28.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(7.0)
                .hover(t.hover)
                .focusable(true)
                .child(glyph(&icons::PLUS, 13.0, t.text_muted))
                .child(text("Add folder").font(t.small()).color(t.text_muted))
                .on_press_tx(|_: &mut State, tx: &mut Tx| {
                    let options = FileDialogOptions {
                        title: "Share a folder".into(),
                        ..Default::default()
                    };
                    tx.open_folder(options, |s: &mut State, result, tx| match result {
                        Ok(Some(path)) => s.apply(Action::AddFolder(path), tx),
                        Ok(None) => {}
                        Err(e) => s.apply(Action::Error(format!("Folder picker: {e}")), tx),
                    });
                }),
        )
        .child(el().grow(1.0))
        .child(server_card(s))
}

fn server_card(s: &State) -> El {
    let t = s.theme;
    let running = s.is_running();
    let idle = s.idle_left();
    let detail = match (running, idle) {
        (true, Some(0)) => "stopping now".to_string(),
        (true, Some(left)) => format!("stops in {}", countdown(left)),
        (true, None) => "stays on".to_string(),
        (false, _) => "phone can't reach this Mac".to_string(),
    };
    col()
        .key("server-card")
        .w_full()
        .padding(10.0)
        .gap(4.0)
        .radius(layout::RADIUS)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(
            row()
                .gap(7.0)
                .center_y()
                .child(el().size(7.0, 7.0).radius(4.0).fill(if running {
                    t.success
                } else {
                    t.text_muted
                }))
                .child(
                    text(if running {
                        "Server running"
                    } else {
                        "Server stopped"
                    })
                    .font(t.small_medium())
                    .color(t.text),
                ),
        )
        .child(
            text(detail)
                .font(t.tiny())
                .color(if matches!(idle, Some(left) if left < 60) {
                    t.warning
                } else {
                    t.text_muted
                }),
        )
        .child(
            row()
                .gap(6.0)
                .child(button(
                    s,
                    "card-toggle",
                    if running { "Stop" } else { "Start" },
                    Action::ToggleServer,
                    if running {
                        Kind::Secondary
                    } else {
                        Kind::Primary
                    },
                ))
                .child(button(s, "card-log", "Log", Action::OpenLog, Kind::Ghost)),
        )
}

// ---------------------------------------------------------------- files

fn files(s: &State) -> El {
    let t = s.theme;
    let entries = s.visible_entries();
    let count = entries.len();
    let mut list = col().key("file-list").w_full().gap(1.0);
    if entries.is_empty() {
        list = list.child(empty_state(
            s,
            "No files yet",
            "Send something from your phone, or drop a file above.",
            "◌",
        ));
    }
    for entry in entries {
        list = list.child(file_row(s, entry));
    }

    let mut toolbar = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(button(s, "files-up", "↑", Action::Up, Kind::Ghost))
        .child(
            text(short_path(&s.dir))
                .font(t.body_medium())
                .color(t.text)
                .max_w(320.0)
                .shrink(),
        )
        .child(el().grow(1.0))
        .child(
            text_input(&s.search, t.body())
                .key("search")
                .placeholder("Search", t.text_muted)
                .single_line()
                .w(150.0)
                .h(28.0)
                .px(8.0)
                .radius(7.0)
                .fill(t.card)
                .color(t.text)
                .caret(t.text, t.selection)
                .on_edit(|s: &mut State| &mut s.search),
        )
        .child(button(
            s,
            "files-refresh",
            "↻",
            Action::Refresh,
            Kind::Ghost,
        ))
        .child(button(
            s,
            "files-sort",
            s.sort.title(),
            Action::SortNext,
            Kind::Ghost,
        ))
        .child(button(
            s,
            "files-select",
            if s.select_mode { "Done" } else { "Select" },
            Action::ToggleSelectMode,
            Kind::Ghost,
        ));
    if s.select_mode {
        toolbar = toolbar
            .child(button(
                s,
                "files-all",
                "All",
                Action::SelectAll,
                Kind::Ghost,
            ))
            .child(button(
                s,
                "files-none",
                "None",
                Action::ClearSelection,
                Kind::Ghost,
            ))
            .child(button(
                s,
                "files-copy",
                "Copy paths",
                Action::CopySelected,
                Kind::Ghost,
            ))
            .child(button(
                s,
                "files-trash",
                "Trash",
                Action::TrashSelected,
                Kind::Ghost,
            ));
    }

    col()
        .key("files")
        .w_full()
        .h_full()
        .gap(12.0)
        .child(toolbar)
        .child(drop_zone(s))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("{count} item{}", if count == 1 { "" } else { "s" }))
                        .font(t.tiny())
                        .color(t.text_muted),
                )
                .child(el().grow(1.0))
                .child(
                    text(if s.select_mode {
                        format!("{} selected", s.selected.len())
                    } else {
                        "Drag a row out to Finder".into()
                    })
                    .font(t.tiny())
                    .color(t.text_muted),
                ),
        )
        .child(
            col()
                .key("list-scroll")
                .w_full()
                .grow(1.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
}

fn drop_zone(s: &State) -> El {
    let t = s.theme;
    col()
        .key("drop-zone")
        .w_full()
        .h(84.0)
        .center()
        .gap(3.0)
        .radius(layout::RADIUS)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(text("Drop files here").font(t.body_medium()).color(t.text))
        .child(
            text("They land in the shared folder, ready for your phone")
                .font(t.small())
                .color(t.text_muted),
        )
        .on_drop_files(|s: &mut State, files, tx| s.apply(Action::SendPaths(files.to_vec()), tx))
}

fn file_row(s: &State, e: &dropx_core::Entry) -> El {
    let t = s.theme;
    let path = e.path.clone();
    let open = path.clone();
    let reveal = path.clone();
    let trash = path.clone();
    let drag = path.clone();
    let dbl = path.clone();
    let selected = s.selected.contains(&e.path);
    let icon: &'static rune::Icon = if e.is_dir {
        &icons::FOLDER
    } else {
        file_icon(&e.name)
    };
    let meta = format!(
        "{} · {}",
        if e.is_dir {
            "Folder".into()
        } else {
            dropx_core::fsops::human_size(e.bytes)
        },
        human_time(e.modified, epoch_now())
    );
    row()
        .key(format!("file-{}", e.name))
        .h(layout::ROW)
        .w_full()
        .px(9.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .fill(if selected {
            t.selection
        } else {
            t.surface.alpha(0.0)
        })
        .hover(t.hover)
        .press(t.press)
        .drag_out(move |_: &State| Some(DragItem::new().file(drag.clone())))
        .child(
            el().size(26.0, 26.0)
                .radius(7.0)
                .fill(if e.is_dir { t.hover } else { t.card })
                .center()
                .child(glyph(
                    icon,
                    14.0,
                    if e.is_dir { t.accent } else { t.text_secondary },
                )),
        )
        .child(
            col()
                .gap(1.0)
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(e.name.clone())
                        .font(t.body_medium())
                        .color(t.text)
                        .single_line(),
                )
                .child(text(meta).font(t.tiny()).color(t.text_muted)),
        )
        .child(
            row()
                .gap(2.0)
                .child(row_button(
                    s,
                    &format!("row-open-{}", e.name),
                    &icons::CHEVRON_RIGHT,
                    Action::Open(open),
                ))
                .child(row_button(
                    s,
                    &format!("row-reveal-{}", e.name),
                    &icons::EYE,
                    Action::Reveal(reveal),
                ))
                .child(row_button(
                    s,
                    &format!("row-trash-{}", e.name),
                    &icons::TRASH,
                    Action::Trash(trash),
                )),
        )
        .on_press_tx(move |s: &mut State, tx: &mut Tx| s.apply(Action::Select(path.clone()), tx))
        .on_double_press_tx(move |s: &mut State, tx: &mut Tx| {
            s.apply(Action::Open(dbl.clone()), tx)
        })
}

// ---------------------------------------------------------------- history

fn history(s: &State) -> El {
    let t = s.theme;
    let mut list = col().key("history-list").w_full().gap(2.0);
    if s.history.is_empty() {
        list = list.child(empty_state(
            s,
            "No transfers yet",
            "Files sent or received will show up here.",
            "↕",
        ));
    }
    for (i, entry) in s.history.iter().enumerate() {
        let (badge, color) = match entry.direction {
            dropx_core::Direction::In => ("IN", t.success),
            dropx_core::Direction::Out => ("OUT", t.accent),
        };
        list = list.child(
            row()
                .key(format!("history-{i}"))
                .w_full()
                .h(layout::ROW)
                .px(9.0)
                .gap(10.0)
                .center_y()
                .radius(7.0)
                .hover(t.hover)
                .child(
                    el().size(34.0, 22.0)
                        .radius(5.0)
                        .fill(color.alpha(0.14))
                        .center()
                        .child(text(badge).font(t.tiny()).color(color)),
                )
                .child(
                    col()
                        .gap(1.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(entry.name.clone())
                                .font(t.body_medium())
                                .color(t.text)
                                .single_line(),
                        )
                        .child(
                            text(s.history_label(entry))
                                .font(t.tiny())
                                .color(t.text_muted),
                        ),
                )
                .child(row_button(
                    s,
                    &format!("history-open-{i}"),
                    &icons::CHEVRON_RIGHT,
                    Action::OpenHistory(i),
                ))
                .child(row_button(
                    s,
                    &format!("history-reveal-{i}"),
                    &icons::EYE,
                    Action::RevealHistory(i),
                )),
        );
    }
    col()
        .key("history")
        .w_full()
        .h_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text("Transfer history").font(t.title()).color(t.text))
                .child(el().grow(1.0))
                .child(button(
                    s,
                    "history-clear",
                    "Clear",
                    Action::ClearHistory,
                    Kind::Ghost,
                )),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
}

// ---------------------------------------------------------------- clipboard

fn clipboard(s: &State) -> El {
    let t = s.theme;
    let from_phone = match &s.clipboard_in {
        Some((path, content)) => {
            let link = first_link(content);
            let shown: String = content.chars().take(4000).collect();
            let mut actions = row().gap(6.0).child(button(
                s,
                "clip-copy",
                "Copy to Mac",
                Action::CopyFromPhone,
                Kind::Primary,
            ));
            if let Some(link) = link.clone() {
                actions = actions.child(button(
                    s,
                    "clip-open",
                    "Open link",
                    Action::OpenLink(link),
                    Kind::Secondary,
                ));
            }
            col()
                .gap(8.0)
                .child(text(file_label(path)).font(t.tiny()).color(t.text_muted))
                .child(
                    col()
                        .padding(10.0)
                        .gap(4.0)
                        .radius(8.0)
                        .fill(t.bg)
                        .border(1.0, t.card_border)
                        .child(text(shown).font(t.mono()).color(t.text)),
                )
                .child(actions)
        }
        None => empty_state(
            s,
            "Nothing from the phone yet",
            "Text you share from the phone lands here.",
            "⌘",
        ),
    };
    col()
        .key("clipboard")
        .w_full()
        .h_full()
        .gap(14.0)
        .child(card(
            s,
            "From the phone",
            col().gap(8.0).w_full().child(from_phone).child(button(
                s,
                "clip-refresh",
                "Check again",
                Action::RefreshClip,
                Kind::Ghost,
            )),
        ))
        .child(card(
            s,
            "To the phone",
            col()
                .gap(8.0)
                .w_full()
                .child(
                    text_input(&s.clipboard_out, t.body())
                        .key("clip-input")
                        .placeholder("Paste text or a link here…", t.text_muted)
                        .h(110.0)
                        .padding(10.0)
                        .radius(8.0)
                        .fill(t.bg)
                        .border(1.0, t.card_border)
                        .color(t.text)
                        .caret(t.text, t.selection)
                        .on_edit(|s: &mut State| &mut s.clipboard_out),
                )
                .child(
                    row()
                        .gap(6.0)
                        .child(button(
                            s,
                            "clip-send",
                            "Send to phone",
                            Action::SendClipboard,
                            Kind::Primary,
                        ))
                        .child(
                            text("Saved as a text file in the shared folder")
                                .font(t.tiny())
                                .color(t.text_muted),
                        ),
                ),
        ))
}

// ---------------------------------------------------------------- settings

fn settings(s: &State) -> El {
    let t = s.theme;
    col()
        .key("settings")
        .w_full()
        .h_full()
        .gap(14.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(text("Settings").font(t.title()).color(t.text))
        .child(card(
            s,
            "Server",
            col()
                .gap(10.0)
                .w_full()
                .child(field(s, "Port", &s.settings_port, "3923", |s| {
                    &mut s.settings_port
                }))
                .child(field(
                    s,
                    "Stop after idle minutes (0 = never)",
                    &s.settings_idle,
                    "10",
                    |s| &mut s.settings_idle,
                ))
                .child(field(
                    s,
                    "Password (not saved)",
                    &s.settings_password,
                    "optional",
                    |s| &mut s.settings_password,
                ))
                .child(
                    row()
                        .gap(6.0)
                        .child(button(
                            s,
                            "settings-save",
                            "Save",
                            Action::SaveSettings,
                            Kind::Primary,
                        ))
                        .child(button(
                            s,
                            "settings-stop",
                            "Stop server",
                            Action::StopServer,
                            Kind::Secondary,
                        )),
                ),
        ))
        .child(card(
            s,
            "Shared folders",
            col()
                .gap(6.0)
                .w_full()
                .children(s.config.folders.iter().map(|folder| {
                    let path = folder.clone();
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(short_path(folder))
                                .font(t.small())
                                .color(t.text)
                                .grow(1.0)
                                .single_line(),
                        )
                        .child(button(
                            s,
                            &format!("folder-remove-{}", folder.display()),
                            "Remove",
                            Action::RemoveFolder(path),
                            Kind::Ghost,
                        ))
                }))
                .child(button(
                    s,
                    "settings-phone-stop",
                    "Stop the server from the phone",
                    Action::RequestStopFromPhone,
                    Kind::Ghost,
                )),
        ))
        .child(card(
            s,
            "Appearance",
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text(if s.theme.dark { "Dark" } else { "Light" })
                        .font(t.body())
                        .color(t.text),
                )
                .child(button(
                    s,
                    "settings-theme",
                    "Switch",
                    Action::ToggleTheme,
                    Kind::Ghost,
                )),
        ))
        .child(card(
            s,
            "Phone app",
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text("Install the APK, or open the web UI in any browser")
                        .font(t.small())
                        .color(t.text_secondary),
                )
                .child(el().grow(1.0))
                .child(button(
                    s,
                    "settings-apk",
                    "Save APK",
                    Action::DownloadApk,
                    Kind::Ghost,
                ))
                .child(button(
                    s,
                    "settings-web",
                    "Web UI",
                    Action::OpenWeb,
                    Kind::Ghost,
                )),
        ))
}

fn field(
    s: &State,
    label: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    pick: fn(&mut State) -> &mut rune::TextEdit,
) -> El {
    let t = s.theme;
    col()
        .gap(4.0)
        .child(text(label).font(t.tiny()).color(t.text_muted))
        .child(
            text_input(edit, t.body())
                .placeholder(placeholder, t.text_muted)
                .single_line()
                .h(30.0)
                .px(8.0)
                .radius(7.0)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .color(t.text)
                .caret(t.text, t.selection)
                .on_edit(pick),
        )
}

// ---------------------------------------------------------------- overlays

fn qr_overlay(s: &State) -> El {
    let t = s.theme;
    let rows = s.qr_rows();
    // Always dark modules on light paper: an inverted code is much less reliable for cameras.
    let ink = t.qr_ink;
    let paper = t.qr_paper;
    let mut grid = col().gap(2.0).padding(10.0).radius(8.0).fill(paper);
    for line in &rows {
        let mut r = row().gap(2.0);
        for dark in line {
            r = r.child(
                el().size(5.0, 5.0)
                    .radius(1.0)
                    .fill(if *dark { ink } else { paper }),
            );
        }
        grid = grid.child(r);
    }
    col()
        .key("qr-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(t.shadow.alpha(0.55))
        .modal(true, |s: &mut State| s.show_qr = false)
        .child(
            col()
                .padding(22.0)
                .gap(12.0)
                .radius(14.0)
                .fill(t.surface)
                .border(1.0, t.card_border)
                .center()
                .child(text("Scan to connect").font(t.title()).color(t.text))
                .child(grid)
                .child(
                    text(format!("http://{}", s.address()))
                        .font(t.mono())
                        .color(t.text_secondary),
                )
                .child(
                    text("Open the phone app, or any browser")
                        .font(t.small())
                        .color(t.text_muted),
                ),
        )
}

fn footer(s: &State) -> El {
    let t = s.theme;
    let mut bar = row()
        .key("footer")
        .w_full()
        .h(34.0)
        .px(layout::PAD)
        .gap(10.0)
        .center_y()
        .fill(t.surface)
        .child(
            text(format!(
                "{} shared folder{}",
                s.config.folders.len(),
                if s.config.folders.len() == 1 { "" } else { "s" }
            ))
            .font(t.tiny())
            .color(t.text_muted),
        )
        .child(el().grow(1.0));
    if let Some(toast) = &s.toast {
        let color = match toast.tone {
            Tone::Info => t.text_secondary,
            Tone::Success => t.success,
            Tone::Error => t.danger,
        };
        bar = bar.child(
            row()
                .key("toast")
                .gap(7.0)
                .center_y()
                .h(22.0)
                .px(9.0)
                .radius(11.0)
                .fill(color.alpha(0.13))
                .on_press_tx(|s: &mut State, tx: &mut Tx| s.apply(Action::DismissToast, tx))
                .child(el().size(6.0, 6.0).radius(3.0).fill(color))
                .child(text(toast.message.clone()).font(t.tiny()).color(color)),
        );
    }
    bar.child(
        text("⌘R refresh · ⌘S share · ⌘K QR · ⌘C copy")
            .font(t.tiny())
            .color(t.text_muted),
    )
}

// ---------------------------------------------------------------- bits

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Primary,
    Secondary,
    Ghost,
}

fn button(s: &State, key: &str, label: &str, action: Action, kind: Kind) -> El {
    let t = s.theme;
    let (fill, fg, border) = match kind {
        Kind::Primary => (t.accent, t.accent_text, t.accent),
        Kind::Secondary => (t.card, t.text, t.card_border),
        Kind::Ghost => (t.surface.alpha(0.0), t.text_secondary, t.surface.alpha(0.0)),
    };
    let hover = match kind {
        Kind::Primary => t.accent.alpha(0.85),
        _ => t.hover,
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .h(28.0)
        .px(10.0)
        .center()
        .radius(7.0)
        .fill(fill)
        .border(1.0, border)
        .hover(hover)
        .press(t.press)
        .focusable(true)
        .focus_ring(2.0, 1.0, t.accent.alpha(0.6))
        .child(text(label).font(t.small_medium()).color(fg))
        .on_press_tx(move |s: &mut State, tx: &mut Tx| s.apply(action.clone(), tx))
}

fn row_button(s: &State, key: &str, icon: &'static rune::Icon, action: Action) -> El {
    let t = s.theme;
    row()
        .key(key)
        .role("button")
        .label(icon.name)
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .hover(t.hover)
        .press(t.press)
        .focusable(true)
        .child(glyph(icon, 13.0, t.text_muted))
        .on_press_tx(move |s: &mut State, tx: &mut Tx| s.apply(action.clone(), tx))
}

fn card(s: &State, title: &str, body: El) -> El {
    let t = s.theme;
    col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(layout::RADIUS)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(text(title).font(t.body_medium()).color(t.text))
        .child(body)
}

fn empty_state(s: &State, title: &str, hint: &str, glyph: &str) -> El {
    let t = s.theme;
    col()
        .w_full()
        .py(26.0)
        .gap(5.0)
        .center()
        .child(text(glyph).font(t.big_number()).color(t.text_muted))
        .child(text(title).font(t.body_medium()).color(t.text_secondary))
        .child(text(hint).font(t.small()).color(t.text_muted))
}

fn section_label(s: &State, label: &str) -> El {
    text(label).font(s.theme.tiny()).color(s.theme.text_muted)
}

fn divider(s: &State) -> El {
    el().w_full().h(1.0).fill(s.theme.card_border)
}

fn tab_icon(tab: Tab) -> &'static rune::Icon {
    match tab {
        Tab::Files => &icons::INBOX,
        Tab::History => &icons::CLOCK,
        Tab::Clipboard => &icons::COPY,
        Tab::Settings => &icons::SLIDERS,
    }
}

fn file_icon(name: &str) -> &'static rune::Icon {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "heic" | "gif" | "webp" => &icons::IMAGE,
        "mp4" | "mkv" | "mov" | "webm" => &icons::PLAY,
        "zip" | "tar" | "gz" | "7z" => &icons::ARCHIVE,
        "apk" => &icons::DEVICE,
        _ => &icons::FILE,
    }
}

fn short_path(path: &Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let full = path.display().to_string();
    if !home.is_empty() && (full == home || full.starts_with(&format!("{home}/"))) {
        format!("~{}", &full[home.len()..])
    } else {
        full
    }
}

fn file_label(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn first_link(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.starts_with("http://") || w.starts_with("https://"))
        .map(|w| w.trim_end_matches(['.', ',', ')', ']']).to_string())
}
