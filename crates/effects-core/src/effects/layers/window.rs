//! A layer's settings window (`LayerEntry::on_edit_clicked`: an `OpenRGBEffectPage` for the
//! layer's effect, without preview button and FPS slider) and the [`UiCtx`] that scopes the
//! layer effect's own items under the layer.

use super::model::Layer;
use crate::color::{from_hex, to_hex};
use crate::effect::{Ids, UiCtx};
use crate::i18n::tr;
use crate::info::BaseField;
use crate::services::Services;
use openrgb_plugin_core::ui::{
    ColorPick, Event, FileDialog, Form, Image, Item, Panel, Slider, Update, Window,
};
use std::path::PathBuf;

const PAGE: &str = "OpenRGBEffectPage";

/// Local id prefix of layer `id`'s items.
pub fn prefix(id: u64) -> String {
    format!("l{id}.")
}

/// Local id of layer `id`'s settings window.
pub fn window_id(id: u64) -> String {
    format!("l{id}.win")
}

fn slider(id: String, label: String, value: u32, min: u32, max: u32) -> Item {
    Item::Slider(Slider {
        id,
        label,
        value: value.into(),
        min: min.into(),
        max: max.into(),
        ..Slider::default()
    })
}

fn spin(id: String, label: String, value: i32) -> Item {
    Item::Int {
        id,
        label,
        value: value.into(),
        min: -100,
        max: 100,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

fn check(id: String, label: String, value: bool) -> Item {
    Item::Check {
        id,
        label,
        value,
        tooltip: String::new(),
    }
}

/// The page's shared settings (speed, second slider, brightness, temperature, tint, colours,
/// random, first colour), FPS left out like `SetFPSSliderVisible(false)`.
fn common(ids: &Ids, layer: &Layer) -> Vec<Item> {
    let id = |s: &str| ids.id(&format!("{}{s}", prefix(layer.id)));
    let info = layer.inst.info();
    let b = &layer.inst.base;
    let mut rows = Vec::new();
    if info.has_speed() {
        rows.push(slider(
            id("speed"),
            tr(PAGE, "Speed"),
            b.speed,
            info.min_speed,
            info.max_speed,
        ));
    }
    if info.has_slider2() {
        rows.push(slider(
            id("slider2"),
            tr(info.class_name, info.slider2_name),
            b.slider2,
            info.min_slider2,
            info.max_slider2,
        ));
    }
    rows.push(slider(
        id("brightness"),
        tr(PAGE, "Brightness"),
        b.brightness,
        0,
        100,
    ));
    rows.push(spin(
        id("temperature"),
        tr(PAGE, "Temperature"),
        b.temperature,
    ));
    rows.push(spin(id("tint"), tr(PAGE, "Tint"), b.tint));
    if info.user_colors > 0 {
        let colors = (0..info.user_colors as usize)
            .map(|i| {
                Item::Color(ColorPick {
                    id: id(&format!("color{i}")),
                    value: to_hex(b.color(i)),
                    ..ColorPick::default()
                })
            })
            .collect();
        rows.push(Item::Panel(Panel {
            label: tr(PAGE, "Colors"),
            horizontal: true,
            items: colors,
            ..Panel::default()
        }));
    }
    if info.supports_random {
        rows.push(check(id("random"), tr(PAGE, "Random"), b.random));
    }
    if info.allow_only_first {
        rows.push(check(
            id("onlyfirst"),
            tr(PAGE, "First color"),
            b.only_first,
        ));
    }
    rows
}

/// The ids the layer effect's own items get.
pub fn custom_ids(ids: &Ids, layer: u64) -> Ids {
    Ids::new(ids.id(&format!("{}c.", prefix(layer))))
}

/// The window for `layer` (ids through `ids`, the Layers effect's scope).
pub fn window(ids: &Ids, layer: &Layer) -> Window {
    let info = layer.inst.info();
    let mut items = vec![
        Item::Label {
            id: String::new(),
            text: format!("<b>{}</b>", tr(info.class_name, info.ui_name)),
        },
        Item::Panel(Panel {
            form: true,
            items: common(ids, layer),
            ..Panel::default()
        }),
    ];
    if info.has_custom_settings {
        items.push(Item::Panel(Panel {
            id: ids.id(&format!("{}custom", prefix(layer.id))),
            title: " ".into(),
            form: true,
            stretch: info.expand_custom_settings,
            items: layer.inst.effect.ui(&custom_ids(ids, layer.id)),
            ..Panel::default()
        }));
    }
    Window {
        id: ids.id(&window_id(layer.id)),
        title: tr(info.class_name, info.ui_name),
        modal: false,
        width: 0,
        height: 0,
        form: Form { items },
    }
}

/// An event of the window (`item` is the id without the layer prefix): the shared settings,
/// or the layer effect's own items (`c.` + their local id).
pub fn on_event(layer: &mut Layer, item: &str, event: &Event, ui: &mut dyn UiCtx) {
    if let Some(local) = item.strip_prefix("c.") {
        let mut local_event = event.clone();
        local.clone_into(&mut local_event.id);
        let mut scoped = ScopedUi::new(ui, layer.id);
        layer.inst.effect.on_ui(&local_event, &mut scoped);
        let rebuild = scoped.rebuild;
        if rebuild {
            let items = layer.inst.effect.ui(&custom_ids(ui.ids(), layer.id));
            ui.update(Update::items(format!("{}custom", prefix(layer.id)), items));
        }
        return;
    }
    let number = event.value_int();
    let to_u32 = |v: i64| u32::try_from(v.max(0)).unwrap_or(0);
    let percent = |v: i64| i32::try_from(v.clamp(-100, 100)).unwrap_or(0);
    let inst = &mut layer.inst;
    match (item, number) {
        ("speed", Some(v)) => inst.set(BaseField::Speed, |b| b.speed = to_u32(v)),
        ("slider2", Some(v)) => inst.set(BaseField::Slider2, |b| b.slider2 = to_u32(v)),
        ("brightness", Some(v)) => {
            inst.set(BaseField::Brightness, |b| b.brightness = to_u32(v).min(100));
        }
        ("temperature", Some(v)) => {
            inst.set(BaseField::Temperature, |b| b.temperature = percent(v));
        }
        ("tint", Some(v)) => inst.set(BaseField::Tint, |b| b.tint = percent(v)),
        _ => {}
    }
    if let Some(v) = event.value_bool() {
        match item {
            "random" => inst.set(BaseField::Random, |b| b.random = v),
            "onlyfirst" => inst.set(BaseField::OnlyFirst, |b| b.only_first = v),
            _ => {}
        }
    }
    if let Some(i) = item
        .strip_prefix("color")
        .and_then(|n| n.parse::<usize>().ok())
        && let Some(hex) = event.value_str()
    {
        let color = from_hex(hex);
        inst.set(BaseField::UserColors, |b| {
            if let Some(slot) = b.user_colors.get_mut(i) {
                *slot = color;
            }
        });
    }
}

/// [`UiCtx`] for a layer's effect: its local ids live under `l<id>.c.` of the Layers effect.
pub struct ScopedUi<'a> {
    parent: &'a mut dyn UiCtx,
    ids: Ids,
    local: String,
    /// The effect asked for its settings to be rebuilt
    pub rebuild: bool,
}

impl<'a> ScopedUi<'a> {
    /// Scopes `parent` to layer `layer`.
    pub fn new(parent: &'a mut dyn UiCtx, layer: u64) -> Self {
        let ids = custom_ids(parent.ids(), layer);
        Self {
            parent,
            ids,
            local: format!("{}c.", prefix(layer)),
            rebuild: false,
        }
    }
}

impl UiCtx for ScopedUi<'_> {
    fn ids(&self) -> &Ids {
        &self.ids
    }

    fn update(&mut self, mut update: Update) {
        update.id = format!("{}{}", self.local, update.id);
        self.parent.update(update);
    }

    fn rebuild(&mut self) {
        self.rebuild = true;
    }

    fn open_window(&mut self, window: Window) {
        self.parent.open_window(window);
    }

    fn close_window(&mut self, id: &str) {
        self.parent.close_window(id);
    }

    fn pick_file(&mut self, dialog: &FileDialog) -> Option<PathBuf> {
        self.parent.pick_file(dialog)
    }

    fn open_url(&mut self, url: &str) {
        self.parent.open_url(url);
    }

    fn settings_dir(&self) -> Option<PathBuf> {
        self.parent.settings_dir()
    }

    fn show_image(&mut self, id: &str, image: &Image) {
        let id = format!("{}{id}", self.local);
        self.parent.show_image(&id, image);
    }

    fn services(&self) -> Option<Services> {
        self.parent.services()
    }

    fn audio_devices(&self) -> Vec<String> {
        self.parent.audio_devices()
    }
}
