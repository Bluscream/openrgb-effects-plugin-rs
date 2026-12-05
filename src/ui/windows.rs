//! Dialogs: rename, save/load/edit pattern (`OpenRGBEffectPage`'s pattern actions,
//! `EffectTabHeader::on_rename_clicked`).

use super::{button, ids, label, row, t};
use crate::state::State;
use effects_core::engine::Source;
use effects_core::json::dump4;
use openrgb_plugin::LogLevel;
use openrgb_plugin::ui::{Event, Form, Item, ListRow, ListView, TextArea, Update, Window};

fn window(id: String, title: String, items: Vec<Item>) -> Window {
    Window {
        id,
        title,
        modal: true,
        width: 0,
        height: 0,
        form: Form { items },
    }
}

fn ok_cancel(effect: u64, prefix: &str) -> Item {
    row(
        ids::page(effect, &format!("{prefix}.buttons")),
        vec![
            button(ids::page(effect, &format!("{prefix}.ok")), "OK"),
            button(ids::page(effect, &format!("{prefix}.cancel")), "Cancel"),
        ],
    )
}

fn list(id: String, names: &[String]) -> Item {
    Item::List(ListView {
        id,
        rows: names
            .iter()
            .map(|n| ListRow {
                key: n.clone(),
                text: n.clone(),
            })
            .collect(),
        value: String::new(),
        stretch: true,
    })
}

fn text_field(id: String, value: &str) -> Item {
    Item::Text {
        id,
        label: String::new(),
        value: value.into(),
        placeholder: String::new(),
        tooltip: String::new(),
    }
}

fn open_rename(state: &State, effect: u64) {
    let name = state
        .engine
        .with(effect, |i| super::page::display_name(i))
        .unwrap_or_default();
    state.host.open_window(&window(
        ids::page(effect, "win.rename"),
        t("EffectTabHeader", "Rename effect"),
        vec![
            label("", t("EffectTabHeader", "New name:")),
            // One line (the C++ uses a multi-line input; long pasted texts broke the list).
            Item::Text {
                id: ids::page(effect, "win.rename.text"),
                label: String::new(),
                value: name,
                placeholder: String::new(),
                tooltip: String::new(),
            },
            ok_cancel(effect, "win.rename"),
        ],
    ));
}

fn patterns(state: &State, effect: u64) -> (String, Vec<String>) {
    let class = state
        .engine
        .with(effect, |i| i.info().class_name.to_owned())
        .unwrap_or_default();
    let names = state
        .files
        .as_ref()
        .map(|f| f.patterns(&class))
        .unwrap_or_default();
    (class, names)
}

fn open_save(state: &State, effect: u64) {
    let (_, names) = patterns(state, effect);
    let mut items = Vec::new();
    if names.is_empty() {
        items.push(label("", "Choose a filename"));
    } else {
        items.push(label("", "Choose an existing pattern from this list:"));
        items.push(list(ids::page(effect, "win.save.list"), &names));
        items.push(label("", "Or create a new one:"));
    }
    items.push(text_field(ids::page(effect, "win.save.name"), "my-pattern"));
    items.push(ok_cancel(effect, "win.save"));
    state.host.open_window(&window(
        ids::page(effect, "win.save"),
        "Save pattern to file...".into(),
        items,
    ));
}

fn open_load(state: &State, effect: u64) {
    let (_, names) = patterns(state, effect);
    let items = if names.is_empty() {
        vec![
            label(
                "",
                "You currently have no patterns for this effect.\nUse the save pattern action first.",
            ),
            button(ids::page(effect, "win.load.cancel"), "OK"),
        ]
    } else {
        vec![
            label("", "Choose a pattern file from this list:"),
            list(ids::page(effect, "win.load.list"), &names),
            ok_cancel(effect, "win.load"),
        ]
    };
    state.host.open_window(&window(
        ids::page(effect, "win.load"),
        "Load pattern from file...".into(),
        items,
    ));
}

fn open_edit(state: &State, effect: u64) {
    let text = state
        .engine
        .with(effect, |i| dump4(&i.to_json(false)))
        .unwrap_or_default();
    let mut w = window(
        ids::page(effect, "win.edit"),
        "Edit or share your settings.".into(),
        vec![
            Item::TextArea(TextArea {
                id: ids::page(effect, "win.edit.text"),
                value: text,
                monospace: true,
                stretch: true,
                ..TextArea::default()
            }),
            row(
                ids::page(effect, "win.edit.buttons"),
                vec![
                    button(ids::page(effect, "win.edit.cancel"), "Cancel"),
                    button(ids::page(effect, "win.edit.copy"), "Copy to clipboard"),
                    button(ids::page(effect, "win.edit.ok"), "Apply"),
                ],
            ),
        ],
    );
    (w.width, w.height) = (520, 600);
    state.host.open_window(&w);
}

/// Window and menu events of an effect page. Returns whether the tabs must be redrawn.
pub fn on_page_event(state: &mut State, effect: u64, item: &str, event: &Event) -> bool {
    match (item, event.key.as_deref()) {
        ("rename", _) => open_rename(state, effect),
        ("close", _) => {
            close(state, effect);
            return true;
        }
        ("preview", _) => super::preview::open(state, effect),
        ("patterns", Some("save")) => open_save(state, effect),
        ("patterns", Some("load")) => open_load(state, effect),
        ("patterns", Some("edit")) => open_edit(state, effect),
        ("patterns", Some("folder")) => {
            if let Some(f) = &state.files {
                let dir = f.patterns_dir();
                let _ = std::fs::create_dir_all(&dir);
                state.host.open_url(&dir.to_string_lossy());
            }
        }
        _ => return on_window(state, effect, item, event),
    }
    false
}

fn close(state: &mut State, effect: u64) {
    let order = state.engine.ids();
    let pos = order.iter().position(|i| *i == effect).unwrap_or(0);
    state.engine.remove(effect);
    state.close_effect_windows(effect);
    if state.current == Some(effect) {
        // QTabWidget shows the neighbour after removing the current tab.
        let rest = state.engine.ids();
        state.current = rest
            .get(pos)
            .or_else(|| pos.checked_sub(1).and_then(|p| rest.get(p)))
            .copied();
    }
}

fn on_window(state: &mut State, effect: u64, item: &str, event: &Event) -> bool {
    if let Some(rest) = item.strip_prefix("win.preview.") {
        super::preview::on_event(state, effect, rest, event);
        return false;
    }
    if item == "win.preview" {
        super::preview::on_event(state, effect, "", event);
        return false;
    }
    let text = |field: &str| {
        event
            .text(&ids::page(effect, field))
            .unwrap_or_default()
            .to_owned()
    };
    let close = |w: &str| state.host.close_window(&ids::page(effect, w));
    match item {
        "win.rename.ok" => {
            let name = effects_core::engine::sanitize_name(&text("win.rename.text"));
            if !name.is_empty() {
                state.engine.with(effect, |i| i.custom_name = name);
            }
            close("win.rename");
            return true;
        }
        "win.save.list" => {
            if let Some(name) = event.value_str() {
                state
                    .host
                    .update_ui(&Update::value(ids::page(effect, "win.save.name"), name));
            }
        }
        "win.save.ok" => {
            save_pattern(state, effect, text("win.save.name").trim());
            close("win.save");
        }
        "win.load.ok" => {
            let name = text("win.load.list");
            load_pattern(state, effect, &name);
            close("win.load");
        }
        "win.edit.copy" => {
            let class = patterns(state, effect).0;
            let body = text("win.edit.text");
            state
                .host
                .set_clipboard(&format!("**{class}**\n```{body}```"));
        }
        "win.edit.ok" => {
            match serde_json::from_str(&text("win.edit.text")) {
                Ok(v) => apply_pattern(state, effect, &v),
                Err(e) => state.log(
                    LogLevel::Warning,
                    format!("Cannot apply effect settings, reason: {e}"),
                ),
            }
            close("win.edit");
        }
        "win.rename.cancel" | "win.save.cancel" | "win.load.cancel" | "win.edit.cancel" => {
            close(item.trim_end_matches(".cancel"));
        }
        _ => {}
    }
    false
}

fn save_pattern(state: &State, effect: u64, name: &str) {
    let Some(files) = &state.files else { return };
    if name.is_empty() {
        return;
    }
    let Some((class, json)) = state
        .engine
        .with(effect, |i| (i.info().class_name, i.to_json(false)))
    else {
        return;
    };
    if let Err(e) = files.save_pattern(class, name, &json) {
        state.log(LogLevel::Warning, format!("Cannot write file: {e}"));
    }
}

fn load_pattern(state: &State, effect: u64, name: &str) {
    let Some(files) = &state.files else { return };
    let class = patterns(state, effect).0;
    let json = files.load_pattern(&class, name);
    if json.is_object() {
        apply_pattern(state, effect, &json);
    }
}

fn apply_pattern(state: &State, effect: u64, json: &serde_json::Value) {
    state
        .engine
        .with(effect, |i| i.apply_json(json, Source::Pattern));
    super::page::sync_all(state, effect);
}
