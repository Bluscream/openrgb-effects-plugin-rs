//! Ambient: mirrors the screen (or a cropped part of it) onto the devices.
//!
//! Image scaling follows Qt's modes: `FastTransformation` picks the nearest source pixel at
//! each target pixel's centre; the 1 x 1 `SmoothTransformation` of "Scaled average" is the
//! rounded box average (Qt's fixed-point smooth scaler can differ by one per channel).

use super::audio_common::number_clamped;
use super::common::{check, slider};
use crate::color::{Color, interpolate};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Category, EffectInfo};
use crate::palette::Rgba;
use crate::services::{ScreenStream, Services, screen_names};
use crate::zone::Zone;
use openrgb_plugin_core::ui::{Canvas, Combo, Event, Form, Image, Item, Panel, Update, Window};
use serde_json::{Value, json};
pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Takes a portion of the screen and reflect it to your devices",
    supports_random: false,
    has_custom_settings: true,
    ..EffectInfo::new("Ambient", "Ambient", Category::Special)
};

const SELECT_WINDOW: &str = "select";

/// Ambient.
pub struct Ambient {
    stream: Option<Box<dyn ScreenStream>>,
    services: Option<Services>,
    frame_seq: u64,
    image: Option<Rgba>,
    screen_index: i32,
    mode: i32,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
    smoothness: u32,
    framerate: u32,
    downsample_width: u32,
    downsample_height: u32,
    custom_downsample_set: bool,
    crop_stream: bool,
    restore_token: String,
    selection: Option<Selection>,
}

/// The rectangle being dragged in the selection window (screen pixels).
#[derive(Debug, Clone, Copy)]
struct Selection {
    start: (i64, i64),
    end: (i64, i64),
}

impl std::fmt::Debug for Ambient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ambient")
            .field("screen_index", &self.screen_index)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl Default for Ambient {
    fn default() -> Self {
        Self {
            stream: None,
            services: None,
            frame_seq: 0,
            image: None,
            // The screen box lists the screens, which selects the first one.
            screen_index: if screen_names().is_empty() { -1 } else { 0 },
            mode: 0,
            left: 0,
            top: 0,
            width: 1,
            height: 1,
            smoothness: 80,
            framerate: initial_framerate(),
            downsample_width: 160,
            downsample_height: 90,
            custom_downsample_set: false,
            crop_stream: false,
            restore_token: String::new(),
            selection: None,
        }
    }
}

/// The global capture FPS, 30 when out of 1..=60.
fn initial_framerate() -> u32 {
    let fps = crate::services::capture_fps();
    if fps <= 0 || fps > 60 {
        30
    } else {
        fps.unsigned_abs()
    }
}

/// `QSize::scaled(w, h, Qt::KeepAspectRatio)`.
fn fit(size: (u32, u32), bounds: (u32, u32)) -> (u32, u32) {
    let (w, h) = (u64::from(size.0), u64::from(size.1.max(1)));
    let rw = u64::from(bounds.1) * w / h;
    if rw <= u64::from(bounds.0) {
        (u32::try_from(rw).unwrap_or(u32::MAX), bounds.1)
    } else {
        let rh = u64::from(bounds.0) * h / w.max(1);
        (bounds.0, u32::try_from(rh).unwrap_or(u32::MAX))
    }
}

/// Nearest-neighbour scaling to `w` x `h` (pixel centres).
fn scale(src: &Rgba, w: usize, h: usize) -> Rgba {
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let sy = ((2 * y + 1) * src.height) / (2 * h.max(1));
        for x in 0..w {
            let sx = ((2 * x + 1) * src.width) / (2 * w.max(1));
            let i = (sy * src.width + sx) * 4;
            data.extend_from_slice(&src.data[i..i + 4]);
        }
    }
    Rgba {
        width: w,
        height: h,
        data,
    }
}

/// `img.copy(QRect(left, top, width, height))`: out-of-image parts are transparent black.
fn crop(src: &Rgba, left: u32, top: u32, width: u32, height: u32) -> Rgba {
    let (w, h) = (width as usize, height as usize);
    let mut data = vec![0u8; w * h * 4];
    for y in 0..h {
        let sy = top as usize + y;
        if sy >= src.height {
            break;
        }
        for x in 0..w {
            let sx = left as usize + x;
            if sx >= src.width {
                break;
            }
            let s = (sy * src.width + sx) * 4;
            let d = (y * w + x) * 4;
            data[d..d + 4].copy_from_slice(&src.data[s..s + 4]);
        }
    }
    Rgba {
        width: w,
        height: h,
        data,
    }
}

fn pixel(img: &Rgba, x: usize, y: usize) -> Color {
    let i = (y * img.width + x) * 4;
    Color::new(img.data[i], img.data[i + 1], img.data[i + 2])
}

/// The rounded average colour (`scaled(1, 1, .., SmoothTransformation)`).
fn average(img: &Rgba) -> Color {
    let n = (img.width * img.height).max(1) as u64;
    let mut sum = [0u64; 3];
    for px in img.data.as_chunks::<4>().0 {
        for c in 0..3 {
            sum[c] += u64::from(px[c]);
        }
    }
    let ch = |s: u64| u8::try_from((s + n / 2) / n).unwrap_or(255);
    Color::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

impl Ambient {
    /// `Smooth(previous, color)`.
    #[allow(clippy::cast_possible_truncation)] // float fraction of the C++ call
    fn smooth(&self, previous: Color, color: Color) -> Color {
        if color == previous {
            return color;
        }
        let fraction = (0.01 * f64::from(100 - self.smoothness.min(100))) as f32;
        interpolate(previous, color, fraction)
    }

    /// The `OnImage` handler: auto downsample size, crop, downscale.
    fn on_image(&mut self, img: &Rgba) {
        if img.width == 0 || img.height == 0 {
            return;
        }
        let size = (
            u32::try_from(img.width).unwrap_or(u32::MAX),
            u32::try_from(img.height).unwrap_or(u32::MAX),
        );
        if !self.custom_downsample_set {
            self.custom_downsample_set = true;
            (self.downsample_width, self.downsample_height) = fit(size, (160, 160));
        }
        let src = if self.crop_stream {
            crop(img, self.left, self.top, self.width, self.height)
        } else {
            img.clone()
        };
        let (dw, dh) = (self.downsample_width, self.downsample_height);
        let big = src.width > dw as usize || src.height > dh as usize;
        self.image = Some(if big {
            let (w, h) = fit(
                (
                    u32::try_from(src.width).unwrap_or(u32::MAX),
                    u32::try_from(src.height).unwrap_or(u32::MAX),
                ),
                (dw, dh),
            );
            scale(&src, w as usize, h as usize)
        } else {
            src
        });
    }

    fn draw(&self, image: &Rgba, zones: &mut [Zone<'_>]) {
        if self.mode == 0 {
            let color = average(image);
            for zone in zones.iter_mut() {
                let smoothed = self.smooth(zone.get_led(0), color);
                zone.set_all(smoothed);
            }
            return;
        }
        if self.mode != 1 {
            return;
        }
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let width = zone.leds();
                let scaled = scale(image, width, 1);
                for i in 0..width {
                    let c = pixel(&scaled, if reverse { width - i - 1 } else { i }, 0);
                    let smoothed = self.smooth(zone.get_led(i), c);
                    zone.set_led(i, smoothed);
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                let scaled = scale(image, width, height);
                for h in 0..height {
                    for w in 0..width {
                        let led = zone.shape.map_at(w, h);
                        if led == u32::MAX {
                            continue;
                        }
                        let c = pixel(&scaled, if reverse { width - w - 1 } else { w }, h);
                        let smoothed = self.smooth(zone.get_led(led as usize), c);
                        zone.set_mapped(led, smoothed);
                    }
                }
            }
        }
    }

    fn open_selection(&mut self, ui: &mut dyn UiCtx) {
        let Some(screens) = ui.services().and_then(|s| s.screen) else {
            return;
        };
        let stream = screens.open(self.screen_index, 1);
        let mut frame = None;
        for _ in 0..40 {
            frame = stream.latest();
            if frame.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let Some((_, img)) = frame else { return };
        let ids = ui.ids().clone();
        let c = INFO.class_name;
        ui.open_window(Window {
            id: ids.id(SELECT_WINDOW),
            title: tr(c, "Select rectangle..."),
            modal: false,
            width: 960,
            height: 600,
            form: Form {
                items: vec![Item::Canvas(Canvas {
                    id: ids.id("select.canvas"),
                    width: 320,
                    height: 180,
                    stretch: true,
                    scale: true,
                    interactive: true,
                    tooltip: String::new(),
                    fill: false,
                })],
            },
        });
        ui.show_image("select.canvas", &rgba_image(&img));
    }

    fn on_selection_mouse(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        let Some(v) = event.value.as_ref() else {
            return;
        };
        let (Some(x), Some(y)) = (
            v.get("x").and_then(Value::as_i64),
            v.get("y").and_then(Value::as_i64),
        ) else {
            return;
        };
        match event.key.as_deref() {
            Some("press") => {
                self.selection = Some(Selection {
                    start: (x, y),
                    end: (x, y),
                });
            }
            Some("move") => {
                if let Some(s) = &mut self.selection {
                    s.end = (x, y);
                }
            }
            Some("release") => {
                if let Some(mut s) = self.selection.take() {
                    s.end = (x, y);
                    let to_u32 = |v: i64| u32::try_from(v.max(0)).unwrap_or(0);
                    self.left = to_u32(s.start.0.min(s.end.0));
                    self.top = to_u32(s.start.1.min(s.end.1));
                    self.width = to_u32((s.end.0 - s.start.0).abs());
                    self.height = to_u32((s.end.1 - s.start.1).abs());
                    for (id, v) in [
                        ("left", self.left),
                        ("top", self.top),
                        ("width", self.width),
                        ("height", self.height),
                    ] {
                        ui.update(Update::value(id, v));
                    }
                    ui.close_window(&ui.ids().id(SELECT_WINDOW));
                }
            }
            _ => {}
        }
    }
}

fn rgba_image(img: &Rgba) -> Image {
    let colors: Vec<Color> = img
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| Color::new(p[0], p[1], p[2]))
        .collect();
    Image::from_colors(
        u32::try_from(img.width).unwrap_or(0),
        u32::try_from(img.height).unwrap_or(0),
        &colors,
    )
}

fn spin(ids: &Ids, id: &str, label: &str, value: u32, min: i64, max: i64) -> Item {
    Item::Int {
        id: ids.id(id),
        label: tr(INFO.class_name, label),
        value: value.into(),
        min,
        max,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

impl Effect for Ambient {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        if let Some(stream) = &self.stream
            && let Some((seq, img)) = stream.latest()
            && seq != self.frame_seq
        {
            self.frame_seq = seq;
            self.on_image(&img);
        }
        let _ = ctx;
        if zones.is_empty() {
            return;
        }
        if self.width == 0 || self.height == 0 {
            for zone in zones.iter_mut() {
                zone.set_all(Color::BLACK);
            }
            return;
        }
        if let Some(image) = self.image.take() {
            self.draw(&image, zones);
            self.image = Some(image);
        }
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.services = Some(services.clone());
        if running {
            if self.stream.is_none()
                && let Some(screens) = &services.screen
            {
                self.stream = Some(screens.open(self.screen_index, self.framerate));
            }
        } else {
            self.stream = None;
        }
    }

    fn save(&self) -> Value {
        json!({
            "left": self.left,
            "top": self.top,
            "height": self.height,
            "width": self.width,
            "mode": self.mode,
            "screen_index": self.screen_index,
            "smoothness": self.smoothness,
            "framerate": self.framerate,
            "downsample_width": self.downsample_width,
            "downsample_height": self.downsample_height,
            "restore_token": self.restore_token,
            "crop_stream": self.crop_stream,
        })
    }

    fn load(&mut self, s: &Value) {
        #[allow(clippy::cast_possible_truncation)] // nlohmann's float-to-int conversion
        let num = |key: &str, min: i64, max: i64| {
            s.get(key)
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .map(|v| v.clamp(min, max))
        };
        let as_u32 = |v: i64| u32::try_from(v).unwrap_or(0);
        if let Some(v) = num("left", 0, 9999) {
            self.left = as_u32(v);
        }
        if let Some(v) = num("top", 0, 9999) {
            self.top = as_u32(v);
        }
        if let Some(v) = num("width", 0, 9999) {
            self.width = as_u32(v);
        }
        if let Some(v) = num("height", 0, 9999) {
            self.height = as_u32(v);
        }
        if let Some(v) = number_clamped(s, "mode", -1, 2) {
            self.mode = if v < 2 { v.into() } else { -1 };
        }
        if let Some(v) = num("screen_index", -1, i64::from(i16::MAX)) {
            let count = i64::try_from(screen_names().len()).unwrap_or(0);
            self.screen_index = if v < count {
                i32::try_from(v).unwrap_or(-1)
            } else {
                -1
            };
        }
        if let Some(v) = num("smoothness", 0, 99) {
            self.smoothness = as_u32(v);
        }
        if let Some(v) = num("framerate", 1, 60) {
            self.framerate = as_u32(v);
        }
        if let Some(v) = s.get("crop_stream").and_then(Value::as_bool) {
            self.crop_stream = v;
        }
        if let Some(v) = num("downsample_width", 16, 3840) {
            self.downsample_width = as_u32(v);
            self.custom_downsample_set = true;
        }
        if let Some(v) = num("downsample_height", 9, 2160) {
            self.downsample_height = as_u32(v);
            self.custom_downsample_set = true;
        }
        if let Some(t) = s.get("restore_token").and_then(Value::as_str) {
            t.clone_into(&mut self.restore_token);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        let t = |s: &str| tr(c, s);
        let mut items = vec![
            Item::Combo(Combo {
                id: ids.id("screen"),
                label: t("Screen"),
                options: screen_names(),
                value: self.screen_index.into(),
                tooltip: String::new(),
            }),
            Item::Combo(Combo {
                id: ids.id("mode"),
                label: t("Mode"),
                options: vec![t("Scaled average"), t("Screen copy")],
                value: self.mode.into(),
                tooltip: String::new(),
            }),
            slider(
                ids.id("smoothness"),
                &t("Smoothness"),
                self.smoothness.into(),
                0,
                99,
            ),
            slider(
                ids.id("framerate"),
                &t("Framerate"),
                self.framerate.into(),
                1,
                60,
            ),
            Item::Panel(Panel {
                horizontal: true,
                label: t("Downsample Size"),
                items: vec![
                    spin(ids, "downsample_width", "", self.downsample_width, 16, 3840),
                    Item::Label {
                        id: String::new(),
                        text: t("x"),
                    },
                    spin(
                        ids,
                        "downsample_height",
                        "",
                        self.downsample_height,
                        9,
                        2160,
                    ),
                ],
                ..Panel::default()
            }),
            check(ids.id("crop_stream"), &t("Crop stream"), self.crop_stream),
        ];
        if self.crop_stream {
            items.push(Item::Panel(Panel {
                id: ids.id("crop_frame"),
                form: true,
                items: vec![
                    Item::Button {
                        id: ids.id("select_rectangle"),
                        label: t("Select rectangle..."),
                    },
                    spin(ids, "left", "Left", self.left, 0, 9999),
                    spin(ids, "top", "Top", self.top, 0, 9999),
                    spin(ids, "width", "Width", self.width, 0, 9999),
                    spin(ids, "height", "Height", self.height, 0, 9999),
                ],
                ..Panel::default()
            }));
        }
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "select_rectangle" => return self.open_selection(ui),
            "select.canvas" if event.event == "mouse" => return self.on_selection_mouse(event, ui),
            "crop_stream" => {
                if let Some(v) = event.value_bool() {
                    // crop_frame->setVisible(value)
                    self.crop_stream = v;
                    ui.rebuild();
                }
                return;
            }
            _ => {}
        }
        let Some(v) = event.value_int() else { return };
        let as_u32 = |min: i64, max: i64| u32::try_from(v.clamp(min, max)).unwrap_or(0);
        match event.id.as_str() {
            "left" => self.left = as_u32(0, 9999),
            "top" => self.top = as_u32(0, 9999),
            "width" => self.width = as_u32(0, 9999),
            "height" => self.height = as_u32(0, 9999),
            "mode" => self.mode = i32::try_from(v).unwrap_or(-1),
            "screen" => {
                self.screen_index = i32::try_from(v).unwrap_or(-1);
                if let Some(s) = &self.stream {
                    s.set_screen(self.screen_index);
                }
            }
            "smoothness" => self.smoothness = as_u32(0, 99),
            "framerate" => {
                self.framerate = as_u32(1, 60);
                if let Some(s) = &self.stream {
                    s.set_fps(self.framerate);
                }
            }
            "downsample_width" => {
                self.downsample_width = as_u32(16, 3840);
                self.custom_downsample_set = true;
            }
            "downsample_height" => {
                self.downsample_height = as_u32(9, 2160);
                self.custom_downsample_set = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Rgba {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&f(x, y));
            }
        }
        Rgba {
            width: w,
            height: h,
            data,
        }
    }

    #[test]
    fn fit_keeps_the_aspect_ratio_like_qsize() {
        assert_eq!(fit((1920, 1080), (160, 160)), (160, 90));
        assert_eq!(fit((1080, 1920), (160, 160)), (90, 160));
    }

    #[test]
    fn frames_are_downsampled_and_averaged() {
        let mut a = Ambient::default();
        let img = solid(320, 180, |x, _| {
            if x < 160 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            }
        });
        a.on_image(&img);
        let small = a.image.as_ref().unwrap();
        assert_eq!((small.width, small.height), (160, 90));
        assert_eq!(average(small), Color::new(128, 0, 128));
        let row = scale(small, 4, 1);
        assert_eq!(pixel(&row, 0, 0), Color::new(255, 0, 0));
        assert_eq!(pixel(&row, 3, 0), Color::new(0, 0, 255));
    }

    #[test]
    fn cropping_takes_the_rectangle() {
        let img = solid(10, 10, |x, y| {
            [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 0, 255]
        });
        let c = crop(&img, 2, 3, 4, 2);
        assert_eq!((c.width, c.height), (4, 2));
        assert_eq!(pixel(&c, 0, 0), Color::new(2, 3, 0));
        assert_eq!(pixel(&c, 3, 1), Color::new(5, 4, 0));
    }

    #[test]
    fn smoothing_moves_part_of_the_way() {
        let a = Ambient::default();
        // smoothness 80: 20 % of the way.
        assert_eq!(
            a.smooth(Color::BLACK, Color::new(100, 0, 0)),
            Color::new(20, 0, 0)
        );
    }
}
