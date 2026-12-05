//! The live preview window (`LivePreviewController`): the effect drawn on a virtual matrix or
//! strip, with presets, custom size, reverse, scaling and brightness.

use super::{grow, ids, label, row, t};
use crate::state::{PreviewSettings, State};
use effects_core::engine::Preview;
use effects_core::zone::ZoneShape;
use openrgb_plugin::ui::{Canvas, Combo, Event, Form, Item, Panel, Slider, Window};
use std::sync::{Arc, PoisonError};

const CTX: &str = "LivePreviewController";

/// `(name, matrix, width, height)`, as in `LivePreviewController.h`.
pub const PRESETS: [(&str, bool, u32, u32); 21] = [
    ("Matrix 8x8", true, 8, 8),
    ("Matrix 8x16", true, 8, 16),
    ("Matrix 8x32", true, 8, 32),
    ("Matrix 8x64", true, 8, 64),
    ("Matrix 16x16", true, 16, 16),
    ("Matrix 16x32", true, 16, 32),
    ("Matrix 16x64", true, 16, 64),
    ("Matrix 32x32", true, 32, 32),
    ("Matrix 32x64", true, 32, 64),
    ("Matrix 64x64", true, 64, 64),
    ("Matrix 64x128", true, 64, 128),
    ("Matrix 128x128", true, 128, 128),
    ("Linear 8 LEDs", false, 8, 1),
    ("Linear 10 LEDs", false, 10, 1),
    ("Linear 12 LEDs", false, 12, 1),
    ("Linear 16 LEDs", false, 16, 1),
    ("Linear 20 LEDs", false, 20, 1),
    ("Linear 24 LEDs", false, 24, 1),
    ("Linear 48 LEDs", false, 48, 1),
    ("Linear 72 LEDs", false, 72, 1),
    ("Linear 128 LEDs", false, 128, 1),
];

/// The default preset ("Matrix 64x64").
const DEFAULT_PRESET: usize = 9;

impl Default for PreviewSettings {
    fn default() -> Self {
        let (_, _, width, height) = PRESETS[DEFAULT_PRESET];
        Self {
            preset: Some(DEFAULT_PRESET),
            width,
            height,
            reverse: false,
            scale: true,
        }
    }
}

fn shape(p: &PreviewSettings) -> ZoneShape {
    let matrix = p.preset.is_none_or(|i| PRESETS[i].1);
    if matrix {
        ZoneShape::matrix(p.width as usize, p.height as usize)
    } else {
        ZoneShape::linear((p.width * p.height) as usize)
    }
}

fn int(id: String, text: String, value: u32) -> Item {
    Item::Int {
        id,
        label: text,
        value: value.into(),
        min: 1,
        max: 1024,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

fn window(state: &State, id: u64, p: &PreviewSettings) -> Window {
    let w = |item: &str| ids::page(id, &format!("win.preview.{item}"));
    let brightness = state
        .preview_brightness
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id)
        .copied()
        .unwrap_or(100);
    let name = state
        .engine
        .with(id, |i| super::page::display_name(i))
        .unwrap_or_default();
    Window {
        id: ids::preview_window(id),
        title: format!("{name} preview"),
        modal: false,
        width: 420,
        height: 520,
        form: Form {
            // LivePreviewController: matrix preset, custom size rows, Reverse / Scale content,
            // brightness, then the image.
            items: vec![
                // Outside the form: the combo spans the full width.
                Item::Combo(Combo {
                    id: w("preset"),
                    options: PRESETS.iter().map(|p| p.0.to_owned()).collect(),
                    value: p.preset.map_or(-1, |i| i64::try_from(i).unwrap_or(0)),
                    ..Combo::default()
                }),
                Item::Panel(Panel {
                    id: w("settings"),
                    form: true,
                    fill_fields: true,
                    items: vec![
                        int(w("width"), t(CTX, "Custom width"), p.width),
                        int(w("height"), t(CTX, "Custom height"), p.height),
                        // Not grid-like: the checkboxes sit side by side at the left.
                        Item::Panel(Panel {
                            id: w("options"),
                            horizontal: true,
                            items: vec![
                                Item::Check {
                                    id: w("reverse"),
                                    label: t(CTX, "Reverse"),
                                    value: p.reverse,
                                    tooltip: String::new(),
                                },
                                Item::Check {
                                    id: w("scale"),
                                    label: t(CTX, "Scale content"),
                                    value: p.scale,
                                    tooltip: String::new(),
                                },
                            ],
                            ..Panel::default()
                        }),
                    ],
                    ..Panel::default()
                }),
                row(
                    w("top"),
                    vec![
                        // A plain icon like the C++ QLabel (labels cannot use the icon font).
                        label("", "☀"),
                        grow(vec![Item::Slider(Slider {
                            id: w("brightness"),
                            value: brightness.into(),
                            max: 100,
                            tooltip: t(CTX, "Brightness"),
                            ..Slider::default()
                        })]),
                    ],
                ),
                Item::Canvas(Canvas {
                    id: ids::preview_canvas(id),
                    width: 256,
                    height: 256,
                    stretch: true,
                    scale: p.scale,
                    // The C++ preview stretches over the whole area.
                    fill: true,
                    ..Canvas::default()
                }),
            ],
        },
    }
}

fn apply(state: &State, id: u64, p: &PreviewSettings) {
    state.engine.set_preview(
        id,
        Some(Preview {
            shape: Arc::new(shape(p)),
            reverse: p.reverse,
        }),
    );
}

/// Opens the preview of effect `id` (`OpenPreview`).
pub fn open(state: &mut State, id: u64) {
    let p = state.previews.entry(id).or_default().clone();
    state.host.open_window(&window(state, id, &p));
    apply(state, id, &p);
}

/// An event of the preview window (`item` after `win.preview.`).
pub fn on_event(state: &mut State, id: u64, item: &str, event: &Event) {
    if event.event == "closed" {
        state.previews.remove(&id);
        state.engine.set_preview(id, None);
        return;
    }
    let Some(mut p) = state.previews.get(&id).cloned() else {
        return;
    };
    let int = event.value_int();
    let mut reopen = false;
    match (item, int) {
        ("brightness", Some(v)) => {
            let v = u32::try_from(v.clamp(0, 100)).unwrap_or(100);
            state
                .preview_brightness
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, v);
            return;
        }
        ("preset", Some(v)) => {
            if let Some((_, _, w, h)) = usize::try_from(v).ok().and_then(|i| PRESETS.get(i)) {
                p.preset = usize::try_from(v).ok();
                (p.width, p.height) = (*w, *h);
                reopen = true;
            }
        }
        ("width", Some(v)) => {
            p.width = u32::try_from(v.clamp(1, 1024)).unwrap_or(1);
            p.preset = None;
        }
        ("height", Some(v)) => {
            p.height = u32::try_from(v.clamp(1, 1024)).unwrap_or(1);
            p.preset = None;
        }
        ("reverse", _) => p.reverse = event.value_bool().unwrap_or(false),
        ("scale", _) => {
            p.scale = event.value_bool().unwrap_or(true);
            reopen = true;
        }
        _ => return,
    }
    state.previews.insert(id, p.clone());
    if reopen {
        state.host.open_window(&window(state, id, &p));
    }
    apply(state, id, &p);
}
