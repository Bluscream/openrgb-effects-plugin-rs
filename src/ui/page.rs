//! An effect's tab: header (start/stop, name, rename, close) and page (common settings, colours,
//! effect settings) — `EffectTabHeader` and `OpenRGBEffectPage`.

use super::effect_ui::EffectUi;
use super::{column, grow, icons, ids, label, row, t};
use crate::state::State;
use effects_core::color::{from_hex, to_hex};
use effects_core::engine::Instance;
use effects_core::info::BaseField;
use effects_core::services::NowPlaying;
use effects_core::{Ids, color::Color};
use openrgb_plugin::ui::{
    Canvas, ColorPick, Event, Image, Item, Menu, MenuEntry, Page, Panel, Slider, Update,
};

const PAGE: &str = "OpenRGBEffectPage";
const HEADER: &str = "EffectTabHeader";

/// The page of effect `id`.
pub fn page(state: &State, id: u64) -> Option<Page> {
    let info_open = state.info_open.contains(&id);
    state.engine.with(id, |inst| Page {
        key: ids::page_key(id),
        title: String::new(),
        header: Vec::new(),
        items: items(id, inst, info_open),
        disabled: false,
    })
}

/// Effect `id`'s row in the effect list (`EffectTabHeader`); clicking it shows the effect.
pub fn list_row(state: &State, id: u64) -> Option<Item> {
    let running = state.engine.is_running(id);
    let selected = state.current == Some(id);
    state.engine.with(id, |inst| {
        Item::Panel(Panel {
            id: ids::page(id, "row"),
            horizontal: true,
            frame: true,
            clickable: true,
            selected,
            items: header(id, inst, running),
            ..Panel::default()
        })
    })
}

fn header(id: u64, inst: &Instance, running: bool) -> Vec<Item> {
    // EffectTabHeader: start/stop switch, name, rename, close.
    let (glyph, state) = running_indicator(running);
    vec![
        icons::tool(ids::page(id, "startstop"), glyph, state),
        // One line cut to the row's width; the full name shows as the tooltip.
        Item::Panel(Panel {
            stretch: true,
            elide: true,
            tooltip: display_name(inst),
            items: vec![label(ids::page(id, "title"), display_name(inst))],
            ..Panel::default()
        }),
        icons::tool(
            ids::page(id, "rename"),
            icons::glyph::RENAME,
            t(HEADER, "Rename effect"),
        ),
        icons::tool(
            ids::page(id, "close"),
            icons::glyph::CLOSE,
            t(HEADER, "Remove effect"),
        ),
    ]
}

/// Glyph and tooltip of the start/stop button (`ToogleRunningIndicator`). The C++ draws the
/// font's `toggle_off` glyph (knob right) while running and `toggle_on` (knob left) while
/// stopped; the names in the font are the other way round.
fn running_indicator(running: bool) -> (char, &'static str) {
    if running {
        (icons::glyph::TOGGLE_OFF, "Started")
    } else {
        (icons::glyph::TOGGLE_ON, "Stopped")
    }
}

/// The tab name: the custom name, or the translated effect name.
pub fn display_name(inst: &Instance) -> String {
    if inst.custom_name.is_empty() {
        t(inst.info().class_name, inst.info().ui_name)
    } else {
        inst.custom_name.clone()
    }
}

/// The expand/collapse glyph: up while the description shows.
fn info_glyph(open: bool) -> char {
    if open {
        icons::glyph::CHEVRON_UP
    } else {
        icons::glyph::CHEVRON_DOWN
    }
}

fn items(id: u64, inst: &Instance, info_open: bool) -> Vec<Item> {
    let info = inst.info();
    // OpenRGBEffectPage: a raised frame with preview, expand, name and Patterns over the
    // description and timing, a frame of common settings, a frame of effect settings.
    let mut items = vec![
        Item::Panel(Panel {
            id: ids::page(id, "head"),
            frame: true,
            items: vec![
                row(
                    ids::page(id, "top"),
                    vec![
                        icons::tool(
                            ids::page(id, "preview"),
                            icons::glyph::TV,
                            t(PAGE, "Preview"),
                        ),
                        icons::tool(
                            ids::page(id, "info"),
                            info_glyph(info_open),
                            t(PAGE, "Expand/Collapse"),
                        ),
                        grow(vec![label(
                            ids::page(id, "name"),
                            format!("<b>{}</b>", t(info.class_name, info.ui_name)),
                        )]),
                        patterns_menu(id),
                    ],
                ),
                column(ids::page(id, "info_panel"), info_items(id, inst, info_open)),
            ],
            ..Panel::default()
        }),
        Item::Panel(Panel {
            id: ids::page(id, "common"),
            frame: true,
            form: true,
            fill_fields: true,
            items: common(id, inst),
            ..Panel::default()
        }),
    ];
    if info.has_custom_settings {
        let scope = Ids::new(ids::custom_prefix(id));
        items.push(Item::Panel(Panel {
            id: ids::page(id, "custom"),
            frame: true,
            // Label/field rows; previews, buttons and checkboxes span the width, like the
            // C++ effects' grid layouts.
            form: true,
            fill_fields: true,
            stretch: info.expand_custom_settings,
            items: inst.effect.ui(&scope),
            ..Panel::default()
        }));
    }
    items
}

fn info_items(id: u64, inst: &Instance, open: bool) -> Vec<Item> {
    if !open {
        return Vec::new();
    }
    let info = inst.info();
    vec![
        label(
            ids::page(id, "desc"),
            format!("<i>{}</i>", t(info.class_name, info.description)),
        ),
        label(ids::page(id, "time"), "-"),
        now_playing_row(id),
    ]
}

/// "Now playing" in the header foldout: art, track text and palette swatches. Filled (and
/// kept current) by [`show_now_playing`].
fn now_playing_row(id: u64) -> Item {
    Item::Panel(Panel {
        id: ids::page(id, "np"),
        horizontal: true,
        items: vec![
            Item::Canvas(Canvas {
                id: ids::page(id, "np.art"),
                width: 64,
                height: 64,
                scale: true,
                fill: true,
                ..Canvas::default()
            }),
            Item::Panel(Panel {
                stretch: true,
                items: vec![
                    label(ids::page(id, "np.text"), "-"),
                    Item::Canvas(Canvas {
                        id: ids::page(id, "np.palette"),
                        width: 96,
                        height: 16,
                        scale: true,
                        fill: true,
                        ..Canvas::default()
                    }),
                ],
                ..Panel::default()
            }),
        ],
        ..Panel::default()
    })
}

/// The foldout's track text: title, artist, album, or "Nothing playing".
#[must_use]
pub fn now_playing_text(np: &NowPlaying) -> String {
    if !np.valid || (np.title.is_empty() && np.artist.is_empty()) {
        return t(PAGE, "Nothing playing");
    }
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut lines = vec![format!(
        "{}: <b>{}</b>",
        t(PAGE, "Now playing"),
        esc(&np.title)
    )];
    for part in [&np.artist, &np.album] {
        if !part.is_empty() {
            lines.push(esc(part));
        }
    }
    lines.join("<br/>")
}

/// Shows the current track in effect `id`'s foldout (when it is open).
pub fn show_now_playing(state: &State, id: u64) {
    if !state.info_open.contains(&id) {
        return;
    }
    let np = state.engine.services().now_playing();
    state.host.update_ui(&Update::text(
        ids::page(id, "np.text"),
        now_playing_text(&np),
    ));
    let has_art = np.valid && !np.thumbnail.rgba.is_empty();
    state
        .host
        .update_ui(&Update::visible(ids::page(id, "np.art"), has_art));
    state.host.update_ui(&Update::visible(
        ids::page(id, "np.palette"),
        np.valid && !np.palette.is_empty(),
    ));
    if has_art {
        state.host.show_image(
            &ids::page(id, "np.art"),
            &Image {
                width: np.thumbnail.width,
                height: np.thumbnail.height,
                rgba: np.thumbnail.rgba.clone(),
            },
        );
    }
    if !np.palette.is_empty() {
        let width = u32::try_from(np.palette.len()).unwrap_or(1);
        state.host.show_image(
            &ids::page(id, "np.palette"),
            &Image::from_colors(width, 1, &np.palette),
        );
    }
}

/// [`show_now_playing`] for every effect (after a track change).
pub fn show_now_playing_all(state: &State) {
    for id in state.engine.ids() {
        show_now_playing(state, id);
    }
}

/// Shows `colors` in effect `id`'s colour pickers (the target of an album-colour fade).
pub fn show_colors(state: &State, id: u64, colors: &[Color]) {
    for (i, c) in colors.iter().enumerate() {
        state.host.update_ui(&Update::value(
            ids::page(id, &format!("color{i}")),
            to_hex(*c),
        ));
    }
}

fn patterns_menu(id: u64) -> Item {
    let entry = |key: &str, text: &str| MenuEntry {
        id: key.into(),
        label: text.into(),
        entries: Vec::new(),
    };
    Item::Menu(Menu {
        id: ids::page(id, "patterns"),
        label: t(PAGE, "Patterns"),
        entries: vec![
            entry("save", "Save pattern"),
            entry("load", "Load pattern"),
            entry("edit", "Edit pattern"),
            entry("folder", "Open patterns folder"),
        ],
        ..Menu::default()
    })
}

fn slider(id: String, text: String, value: u32, min: u32, max: u32) -> Item {
    Item::Slider(Slider {
        id,
        label: text,
        value: value.into(),
        min: min.into(),
        max: max.into(),
        ..Slider::default()
    })
}

fn spin(id: String, text: String, value: i32) -> Item {
    Item::Int {
        id,
        label: text,
        value: value.into(),
        min: -100,
        max: 100,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

fn check(id: String, text: String, value: bool) -> Item {
    Item::Check {
        id,
        label: text,
        value,
        tooltip: String::new(),
    }
}

fn common(id: u64, inst: &Instance) -> Vec<Item> {
    let info = inst.info();
    let b = &inst.base;
    // The C++ grid order: Brightness, FPS, Temperature + Tint, Speed, slider 2, colours.
    let mut rows = vec![
        slider(
            ids::page(id, "brightness"),
            t(PAGE, "Brightness"),
            b.brightness,
            0,
            100,
        ),
        slider(ids::page(id, "fps"), t(PAGE, "FPS"), b.fps, 1, 60),
        check(
            ids::page(id, "album_only"),
            t(PAGE, "Only album-art colours"),
            b.album_only,
        ),
        Item::Panel(Panel {
            id: ids::page(id, "temperature_row"),
            label: t(PAGE, "Temperature"),
            horizontal: true,
            fill_fields: true,
            items: vec![
                spin(
                    ids::page(id, "temperature"),
                    t(PAGE, "Temperature"),
                    b.temperature,
                ),
                label("", t(PAGE, "Tint")),
                spin(ids::page(id, "tint"), t(PAGE, "Tint"), b.tint),
            ],
            ..Panel::default()
        }),
    ];
    if info.has_speed() {
        rows.push(slider(
            ids::page(id, "speed"),
            t(PAGE, "Speed"),
            b.speed,
            info.min_speed,
            info.max_speed,
        ));
    }
    if info.has_slider2() {
        let name = t(info.class_name, info.slider2_name);
        rows.push(slider(
            ids::page(id, "slider2"),
            name,
            b.slider2,
            info.min_slider2,
            info.max_slider2,
        ));
    }
    if info.user_colors > 0 {
        let mut colors: Vec<Item> = (0..info.user_colors as usize)
            .map(|i| {
                Item::Color(ColorPick {
                    id: ids::page(id, &format!("color{i}")),
                    value: to_hex(b.color(i)),
                    ..ColorPick::default()
                })
            })
            .collect();
        colors.push(Item::Check {
            id: ids::page(id, "nowplaying"),
            label: t(PAGE, "Use now-playing colours"),
            value: b.now_playing,
            tooltip: t(
                PAGE,
                "Replace these colours with the album art palette whenever the track changes",
            ),
        });
        colors.push(Item::Check {
            id: ids::page(id, "album_dominant"),
            label: t(PAGE, "Dominant colour only"),
            value: b.album_dominant,
            tooltip: t(
                PAGE,
                "With now-playing colours: every colour takes the album's main colour",
            ),
        });
        rows.push(Item::Panel(Panel {
            id: ids::page(id, "colors"),
            label: t(PAGE, "Colors"),
            horizontal: true,
            items: colors,
            ..Panel::default()
        }));
    }
    let mut options = Vec::new();
    if info.supports_random {
        options.push(check(ids::page(id, "random"), t(PAGE, "Random"), b.random));
    }
    if info.allow_only_first {
        options.push(check(
            ids::page(id, "onlyfirst"),
            t(PAGE, "First color"),
            b.only_first,
        ));
    }
    if !options.is_empty() {
        rows.push(Item::Panel(Panel {
            id: ids::page(id, "color_options"),
            label: t(PAGE, "Colors settings"),
            horizontal: true,
            items: options,
            ..Panel::default()
        }));
    }
    rows
}

/// Rebuilds a page's panels in the current language.
pub fn relabel(state: &State, id: u64) {
    let info_open = state.info_open.contains(&id);
    let Some(items) = state.engine.with(id, |inst| items(id, inst, info_open)) else {
        return;
    };
    for item in items {
        if let Item::Panel(p) = item
            && !p.id.is_empty()
        {
            state.host.update_ui(&Update::items(p.id, p.items));
        }
    }
}

/// Re-sends every common control and the effect settings (after loading a pattern).
pub fn sync_all(state: &State, id: u64) {
    let Some((items, custom)) = state.engine.with(id, |inst| {
        let scope = Ids::new(ids::custom_prefix(id));
        (
            common(id, inst),
            inst.info()
                .has_custom_settings
                .then(|| inst.effect.ui(&scope)),
        )
    }) else {
        return;
    };
    state
        .host
        .update_ui(&Update::items(ids::page(id, "common"), items));
    if let Some(custom) = custom {
        state
            .host
            .update_ui(&Update::items(ids::page(id, "custom"), custom));
    }
}

/// An event on effect `id`'s page or header. Returns true when the tab list must be redrawn.
pub fn on_event(state: &mut State, id: u64, item: &str, event: &Event) -> bool {
    if let Some(local) = item.strip_prefix("c.") {
        on_custom(state, id, local, event);
        return false;
    }
    let int = event.value_int();
    let as_u32 = |v: i64| u32::try_from(v.max(0)).unwrap_or(0);
    let signed = |v: i64| i32::try_from(v).unwrap_or(0);
    let set = |field: BaseField, apply: &dyn Fn(&mut effects_core::Base)| {
        state.engine.with(id, |i| i.set(field, |b| apply(b)));
    };
    match (item, int) {
        ("speed", Some(v)) => set(BaseField::Speed, &|b| b.speed = as_u32(v)),
        ("slider2", Some(v)) => set(BaseField::Slider2, &|b| b.slider2 = as_u32(v)),
        ("brightness", Some(v)) => set(BaseField::Brightness, &|b| b.brightness = as_u32(v)),
        ("temperature", Some(v)) => set(BaseField::Temperature, &|b| b.temperature = signed(v)),
        ("tint", Some(v)) => set(BaseField::Tint, &|b| b.tint = signed(v)),
        ("fps", Some(v)) => set(BaseField::Fps, &|b| b.fps = as_u32(v).max(1)),
        _ => return on_other(state, id, item, event),
    }
    false
}

fn on_other(state: &mut State, id: u64, item: &str, event: &Event) -> bool {
    match item {
        "album_only" => {
            // Read by the frame thread; nothing to announce to the effect.
            let on = event.value_bool().unwrap_or(false);
            state.engine.with(id, |i| i.base.album_only = on);
            false
        }
        "album_dominant" => {
            let on = event.value_bool().unwrap_or(false);
            let using = state
                .engine
                .with(id, |i| {
                    i.base.album_dominant = on;
                    i.base.now_playing
                })
                .unwrap_or(false);
            if using {
                crate::nowplaying::apply_palette(state, id);
            }
            false
        }
        "random" | "onlyfirst" | "nowplaying" => {
            let on = event.value_bool().unwrap_or(false);
            let field = match item {
                "random" => BaseField::Random,
                "onlyfirst" => BaseField::OnlyFirst,
                _ => BaseField::UserColors,
            };
            state.engine.with(id, |i| {
                i.set(field, |b| match item {
                    "random" => b.random = on,
                    "onlyfirst" => b.only_first = on,
                    _ => b.now_playing = on,
                });
            });
            if item == "nowplaying" && on {
                crate::nowplaying::apply_palette(state, id);
            }
            false
        }
        "row" => {
            // A click on an effect's list row shows it (the hidden tab bar's job before).
            state.current = Some(id);
            true
        }
        "startstop" => {
            // A plain button showing the state (EffectTabHeader::on_start_stop_clicked).
            if state.engine.is_running(id) {
                state.engine.stop(id);
            } else {
                state.engine.start(id);
            }
            true
        }
        "info" => {
            let open = !state.info_open.contains(&id);
            if open {
                state.info_open.insert(id);
            } else {
                state.info_open.remove(&id);
            }
            let items = state
                .engine
                .with(id, |i| info_items(id, i, open))
                .unwrap_or_default();
            state
                .host
                .update_ui(&Update::items(ids::page(id, "info_panel"), items));
            state.host.update_ui(&Update::label(
                ids::page(id, "info"),
                info_glyph(open).to_string(),
            ));
            show_now_playing(state, id);
            false
        }
        _ => on_color_or_window(state, id, item, event),
    }
}

fn on_color_or_window(state: &mut State, id: u64, item: &str, event: &Event) -> bool {
    if let Some(index) = item
        .strip_prefix("color")
        .and_then(|n| n.parse::<usize>().ok())
    {
        if let Some(hex) = event.value_str() {
            let color: Color = from_hex(hex);
            state.engine.with(id, |i| {
                i.set(BaseField::UserColors, |b| {
                    if index < b.user_colors.len() {
                        b.user_colors[index] = color;
                    }
                });
            });
        }
        return false;
    }
    super::windows::on_page_event(state, id, item, event)
}

fn on_custom(state: &State, id: u64, local: &str, event: &Event) {
    let mut local_event = event.clone();
    local.clone_into(&mut local_event.id);
    let scope = Ids::new(ids::custom_prefix(id));
    let mut ui = EffectUi::new(state, scope.clone());
    let rebuilt = state.engine.with(id, |inst| {
        inst.effect.on_ui(&local_event, &mut ui);
        ui.rebuild_requested().then(|| inst.effect.ui(&scope))
    });
    ui.flush();
    if let Some(Some(items)) = rebuilt {
        state
            .host
            .update_ui(&Update::items(ids::page(id, "custom"), items));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_playing_text_lists_the_track_or_says_nothing_plays() {
        assert_eq!(now_playing_text(&NowPlaying::default()), "Nothing playing");
        let np = NowPlaying {
            valid: true,
            title: "A <b>".into(),
            artist: "B & C".into(),
            ..NowPlaying::default()
        };
        assert_eq!(
            now_playing_text(&np),
            "Now playing: <b>A &lt;b&gt;</b><br/>B &amp; C"
        );
    }

    #[test]
    fn the_running_indicator_uses_the_cpp_glyphs() {
        assert_eq!(running_indicator(true), ('\u{E0F0}', "Started"));
        assert_eq!(running_indicator(false), ('\u{E0F1}', "Stopped"));
    }
}
