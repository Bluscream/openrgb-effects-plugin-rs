//! Shaders: renders a GLSL program (Shadertoy style, see `crate::shader`) and maps the image
//! onto the devices.
//!
//! Differences from the C++: the C++ renders on its own thread at the effect's FPS and the
//! LEDs show the latest finished image (one frame behind the uniforms); here each frame renders
//! synchronously through the [`crate::shader::ShaderService`], with the time just advanced. The
//! program always compiles as GLSL 450 (the `#version` field is kept for the JSON). The code
//! editor's colour styles are fixed to `GLSLHighlighter`'s colours.

mod editor;
pub mod embedded;
mod files;

use super::audio_common::number_clamped;
use super::common::check;
use crate::audio::AudioClient;
use crate::color::Color;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Base, Category, EffectInfo};
use crate::palette::Rgba;
use crate::services::{Services, settings_dir};
use crate::shader::{ShaderFrame, ShaderProgram, ShaderRenderer};
use crate::zone::Zone;
use editor::{Action, Editor};
use fastrand::Rng;
use openrgb_plugin_core::ui::{
    Canvas, Combo, Event, Form, Image, Item, ListRow, ListView, Panel, Update, Window,
};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Unleash the power of OpenRGB with GL shaders",
    supports_random: false,
    min_speed: 1,
    max_speed: 2000,
    has_custom_settings: true,
    ..EffectInfo::new("Shaders", "Shaders", Category::Special)
};

const SAVE_WINDOW: &str = "save";

/// The combo's entries: bundled shaders as `:/shaders/<name>` and the custom files, sorted
/// together like the C++ `QStringList::sort`.
fn shader_paths() -> Vec<String> {
    let mut paths: Vec<String> = embedded::EMBEDDED
        .iter()
        .map(|(name, _)| format!(":/shaders/{name}"))
        .collect();
    if let Some(dir) = settings_dir() {
        paths.extend(files::list(&dir));
    }
    paths.sort();
    paths
}

/// What the combo shows: `path.split("/").last()`.
fn display_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn read_shader(path: &str) -> Option<String> {
    if let Some(name) = path.strip_prefix(":/shaders/") {
        return embedded::EMBEDDED
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, s)| (*s).to_owned());
    }
    std::fs::read_to_string(path).ok()
}

/// `QImage::scaled(w, h)` (fast transformation): nearest pixel at each target pixel centre.
fn sample(img: &Rgba, col: usize, row: usize, cols: usize, rows: usize) -> Color {
    let sx = ((2 * col + 1) * img.width) / (2 * cols.max(1));
    let sy = ((2 * row + 1) * img.height) / (2 * rows.max(1));
    let off = (sy.min(img.height - 1) * img.width + sx.min(img.width - 1)) * 4;
    Color::new(img.data[off], img.data[off + 1], img.data[off + 2])
}

/// Maps the image onto the zones (`copy.scaled(width, height)` per zone).
fn draw(image: &Rgba, zones: &mut [Zone<'_>]) {
    if image.width == 0 || image.height == 0 {
        return;
    }
    for zone in zones.iter_mut() {
        if zone.shape.is_linear() {
            let width = zone.leds();
            for i in 0..width {
                zone.set_led(i, sample(image, i, 0, width, 1));
            }
        } else if zone.shape.is_matrix() {
            let (width, height) = (zone.shape.width, zone.shape.height);
            for h in 0..height {
                for w in 0..width {
                    zone.set_cell(w, h, sample(image, w, h, width, height));
                }
            }
        }
    }
}

/// Shaders.
// The C++ members (show/invert/audio checkboxes) plus run state, independent switches.
#[allow(clippy::struct_excessive_bools)]
pub struct Shaders {
    program: ShaderProgram,
    renderer: Option<Box<dyn ShaderRenderer>>,
    recompile: bool,
    log: String,
    services: Option<Services>,
    running: bool,
    image: Option<Rgba>,
    preview: Option<Image>,
    editor: Editor,
    audio: AudioClient,
    paths: Vec<String>,
    current_shader: i64,
    time: f32,
    width: u32,
    height: u32,
    show_rendering: bool,
    use_audio: bool,
    invert_time: bool,
    save_name: String,
}

impl std::fmt::Debug for Shaders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shaders")
            .field("program", &self.program)
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}

impl Default for Shaders {
    fn default() -> Self {
        let mut s = Self {
            program: ShaderProgram::default(),
            renderer: None,
            recompile: true,
            log: String::new(),
            services: None,
            running: false,
            image: None,
            preview: None,
            editor: Editor::default(),
            audio: AudioClient::new(),
            paths: shader_paths(),
            current_shader: -1,
            time: 0.0,
            width: 128,
            height: 128,
            show_rendering: false,
            use_audio: false,
            invert_time: false,
            save_name: String::new(),
        };
        // Filling the combo selects its first entry, which loads that shader.
        if !s.paths.is_empty() {
            s.select_shader(0);
        }
        s
    }
}

impl Shaders {
    /// `on_shaders_currentIndexChanged`: a new program running the file as its main pass.
    fn select_shader(&mut self, index: i64) {
        self.current_shader = index;
        let Some(path) = usize::try_from(index).ok().and_then(|i| self.paths.get(i)) else {
            return;
        };
        let mut program = ShaderProgram::with_main(&read_shader(path).unwrap_or_default());
        program.width = self.width;
        program.height = self.height;
        self.set_program(program);
    }

    /// `ShaderRenderer::SetProgram` + `GLSLCodeEditor::SetProgram`.
    fn set_program(&mut self, program: ShaderProgram) {
        self.editor.set_program(&program);
        self.program = program;
        self.recompile = true;
    }

    /// `Resize`: the program renders at the effect's size.
    fn resize(&mut self) {
        self.program.width = self.width;
        self.program.height = self.height;
        self.recompile = true;
    }

    /// Compiles when needed; the log goes to the editor.
    fn ensure_renderer(&mut self, services: &Services) {
        if !self.recompile {
            return;
        }
        self.recompile = false;
        self.renderer = None;
        self.log = match &services.shaders {
            Some(s) => match s.create(&self.program) {
                Ok(r) => {
                    let log = r.log();
                    self.renderer = Some(r);
                    log
                }
                Err(e) => e,
            },
            None => "No shader renderer available".into(),
        };
    }

    fn set_audio_running(&mut self, services: &Services) {
        self.audio
            .state_changed(self.running && self.use_audio, services);
    }

    fn open_save(&mut self, ui: &mut dyn UiCtx) {
        let ids = ui.ids().clone();
        let c = INFO.class_name;
        let existing = settings_dir().map(|d| files::list(&d)).unwrap_or_default();
        tr(c, "my-shader").clone_into(&mut self.save_name);
        let mut items = Vec::new();
        if existing.is_empty() {
            items.push(label(tr(c, "Choose a filename")));
        } else {
            items.push(label(tr(c, "Overwrite existing shader:")));
            items.push(Item::List(ListView {
                id: ids.id("save.list"),
                rows: existing
                    .iter()
                    .map(|p| {
                        let name = display_name(p).to_owned();
                        ListRow {
                            key: name.clone(),
                            text: name,
                        }
                    })
                    .collect(),
                value: String::new(),
                stretch: true,
            }));
            items.push(label(tr(c, "Or create a new one:")));
        }
        items.push(Item::Text {
            id: ids.id("save.name"),
            label: String::new(),
            value: self.save_name.clone(),
            placeholder: String::new(),
            tooltip: String::new(),
        });
        items.push(Item::Panel(Panel {
            horizontal: true,
            items: vec![
                Item::Button {
                    id: ids.id("save.ok"),
                    label: tr(c, "OK"),
                },
                Item::Button {
                    id: ids.id("save.cancel"),
                    label: tr(c, "Cancel"),
                },
            ],
            ..Panel::default()
        }));
        ui.open_window(Window {
            id: ids.id(SAVE_WINDOW),
            title: tr(c, "Save shader to file..."),
            modal: true,
            width: 0,
            height: 0,
            form: Form { items },
        });
    }

    fn on_save_event(&mut self, item: &str, event: &Event, ui: &mut dyn UiCtx) {
        match item {
            "list" => {
                if let Some(v) = event.value_str() {
                    v.clone_into(&mut self.save_name);
                    ui.update(Update::value("save.name", v));
                }
            }
            "name" => event
                .value_str()
                .unwrap_or_default()
                .clone_into(&mut self.save_name),
            "ok" => {
                let name = self.save_name.trim().to_owned();
                if !name.is_empty()
                    && let Some(dir) = settings_dir()
                    && let Err(e) =
                        files::save(&dir, &name, &self.program.main_pass.fragment_shader)
                {
                    self.log = format!("Cannot save shader: {e}");
                }
                ui.close_window(&ui.ids().id(SAVE_WINDOW));
            }
            "cancel" => ui.close_window(&ui.ids().id(SAVE_WINDOW)),
            _ => {}
        }
    }

    fn on_editor_event(&mut self, item: &str, event: &Event, ui: &mut dyn UiCtx) {
        if let Action::Apply(mut program) = self.editor.on_event(item, event, ui, &self.log) {
            // Applied: program->Resize(width, height); SetProgram(program).
            program.width = self.width;
            program.height = self.height;
            self.program = *program;
            self.recompile = true;
            if let Some(services) = ui.services() {
                self.ensure_renderer(&services);
                ui.update(Update::text("editor.logs", self.log.clone()));
            }
        }
    }
}

fn label(text: String) -> Item {
    Item::Label {
        id: String::new(),
        text,
    }
}

fn spin(ids: &Ids, id: &str, text: &str, value: u32) -> Item {
    Item::Int {
        id: ids.id(id),
        label: tr(INFO.class_name, text),
        value: value.into(),
        min: 1,
        max: 512,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

fn button(ids: &Ids, id: &str, text: &str) -> Item {
    Item::Button {
        id: ids.id(id),
        label: tr(INFO.class_name, text),
    }
}

impl Effect for Shaders {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 1000;
    }

    #[allow(clippy::cast_possible_truncation)] // float time of the C++
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let new_time =
            (f64::from(self.time) + 0.001 * f64::from(b.speed) / f64::from(b.fps_f32())) as f32;
        // If we run out of precision and time stands still, reset it.
        #[allow(clippy::float_cmp)] // the C++ compares exactly
        let stuck = self.time == new_time;
        self.time = if stuck { 0.0 } else { new_time };
        if self.use_audio {
            self.audio.process(b.fps, ctx.services);
        }
        self.ensure_renderer(ctx.services);
        let time = if self.invert_time {
            -self.time
        } else {
            self.time
        };
        let audio = self.audio.data().fft_fltr;
        let frame = ShaderFrame {
            time,
            audio: &audio,
        };
        if let Some(r) = &mut self.renderer
            && let Some(img) = r.render(&frame)
        {
            self.image = Some(img);
        }
        let Some(image) = self.image.take() else {
            return;
        };
        draw(&image, zones);
        if self.show_rendering {
            let colors: Vec<Color> = image
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| Color::new(p[0], p[1], p[2]))
                .collect();
            self.preview = Some(Image::from_colors(
                u32::try_from(image.width).unwrap_or(0),
                u32::try_from(image.height).unwrap_or(0),
                &colors,
            ));
        }
        self.image = Some(image);
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.running = running;
        self.services = Some(services.clone());
        if running {
            // ShaderRenderer::Start recompiles.
            self.recompile = true;
        } else {
            self.renderer = None;
            self.image = None;
        }
        self.set_audio_running(services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        self.preview.take().map(|p| ("preview", p))
    }

    fn save(&self) -> Value {
        let name = usize::try_from(self.current_shader)
            .ok()
            .and_then(|i| self.paths.get(i))
            .map(|p| display_name(p).to_owned())
            .unwrap_or_default();
        json!({
            "shader_name": name,
            "shader_program": self.program.to_json(),
            "width": self.width,
            "height": self.height,
            "show_rendering": self.show_rendering,
            "invert_time": self.invert_time,
            "use_audio": self.use_audio,
            "audio_settings": self.audio.save(),
        })
    }

    fn load(&mut self, s: &Value) {
        if let Some(name) = s.get("shader_name").and_then(Value::as_str)
            && let Some(i) = self.paths.iter().position(|p| display_name(p) == name)
        {
            let i = i64::try_from(i).unwrap_or(-1);
            // setCurrentText only reloads when the selection changes.
            if i != self.current_shader {
                self.select_shader(i);
            }
        }
        if let Some(p) = s.get("shader_program") {
            self.set_program(ShaderProgram::from_json(p));
        }
        let size = |k: &str| number_clamped(s, k, 1, 512).and_then(|v| u32::try_from(v).ok());
        // The spin boxes only resize the program when their value changes.
        if let Some(w) = size("width")
            && w != self.width
        {
            self.width = w;
            self.resize();
        }
        if let Some(h) = size("height")
            && h != self.height
        {
            self.height = h;
            self.resize();
        }
        let flag = |k: &str| s.get(k).and_then(Value::as_bool);
        if let Some(v) = flag("show_rendering") {
            self.show_rendering = v;
        }
        if let Some(v) = flag("invert_time") {
            self.invert_time = v;
        }
        if let Some(v) = flag("use_audio") {
            self.use_audio = v;
            if let Some(services) = self.services.clone() {
                self.set_audio_running(&services);
            }
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        // C++ grid: preview, size, show rendering, use audio | audio settings,
        // invert time | reset time, shader list | edit | save as | open folder.
        let mut items = Vec::new();
        if self.show_rendering {
            // A plain QLabel (no scaled contents): the frame at its native size.
            items.push(Item::Canvas(Canvas {
                id: ids.id("preview"),
                width: 128,
                height: 128,
                scale: true,
                ..Canvas::default()
            }));
        }
        items.push(Item::Panel(Panel {
            horizontal: true,
            items: vec![
                spin(ids, "width", "Width", self.width),
                spin(ids, "height", "Height", self.height),
            ],
            ..Panel::default()
        }));
        items.push(check(
            ids.id("show_rendering"),
            &tr(c, "Show rendering"),
            self.show_rendering,
        ));
        items.push(check(
            ids.id("use_audio"),
            &tr(c, "Use audio"),
            self.use_audio,
        ));
        if self.use_audio {
            items.push(AudioClient::button(ids, c));
        }
        items.push(check(
            ids.id("invert_time"),
            &tr(c, "Invert time"),
            self.invert_time,
        ));
        items.push(button(ids, "time_reset", "Reset time"));
        items.push(Item::Combo(Combo {
            id: ids.id("shaders"),
            label: String::new(),
            options: self
                .paths
                .iter()
                .map(|p| display_name(p).to_owned())
                .collect(),
            value: self.current_shader,
            tooltip: String::new(),
        }));
        items.push(Item::Panel(Panel {
            horizontal: true,
            items: vec![
                button(ids, "edit", "Edit shader"),
                button(ids, "save_shader_as", "Save shader as..."),
                button(ids, "open_shaders_folder", "Open shaders folder"),
            ],
            ..Panel::default()
        }));
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        let id = event.id.clone();
        if let Some(item) = id.strip_prefix("editor.") {
            return self.on_editor_event(item, event, ui);
        }
        if id == editor::WINDOW {
            if event.event == "closed" {
                self.editor.open = false;
            }
            return;
        }
        if let Some(item) = id.strip_prefix("save.") {
            return self.on_save_event(item, event, ui);
        }
        let flag = event.value_bool();
        match (id.as_str(), flag) {
            ("show_rendering", Some(v)) => {
                self.show_rendering = v;
                ui.rebuild();
            }
            ("invert_time", Some(v)) => self.invert_time = v,
            ("use_audio", Some(v)) => {
                // audio_settings->setVisible(state); start/stop the capture while running.
                self.use_audio = v;
                if let Some(services) = ui.services() {
                    self.set_audio_running(&services);
                }
                ui.rebuild();
            }
            _ => {}
        }
        match id.as_str() {
            "shaders" => {
                if let Some(i) = event.value_int() {
                    self.select_shader(i);
                    if self.editor.open {
                        self.editor.show(ui, &self.log);
                    }
                }
            }
            "width" | "height" => {
                let v = event
                    .value_int()
                    .and_then(|v| u32::try_from(v.clamp(1, 512)).ok())
                    .unwrap_or(1);
                if id == "width" {
                    self.width = v;
                } else {
                    self.height = v;
                }
                self.resize();
            }
            "edit" => self.editor.show(ui, &self.log),
            "time_reset" => self.time = 0.0,
            "save_shader_as" => self.open_save(ui),
            "open_shaders_folder" => {
                if let Some(dir) = settings_dir() {
                    let folder = files::shaders_dir(&dir);
                    let _ = std::fs::create_dir_all(&folder);
                    ui.open_url(&folder.to_string_lossy());
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
