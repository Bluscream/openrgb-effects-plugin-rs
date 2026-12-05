//! The shader editor window (`GLSLCodeEditor` with its `ShaderPassEditor` tabs,
//! `ShaderFileTabHeader` and `NewShaderPassTabHeader`). It edits a copy of the program;
//! "Apply" hands the copy to the effect.

use crate::effect::{Ids, UiCtx};
use crate::i18n::tr;
use crate::shader::{PassKind, ShaderPass, ShaderProgram};
use openrgb_plugin_core::ui::{
    Combo, Event, FileDialog, Form, Highlight, Item, Page, Panel, Tabs, TextArea, Tool, Update,
    Window,
};

/// Local id of the window; its items start with `editor.`.
pub const WINDOW: &str = "editor";
const README: &str = "https://gitlab.com/OpenRGBDevelopers/OpenRGBEffectsPlugin/-/blob/master/Effects/Shaders/README.md";

/// `GLSLHighlighter`'s keyword list (preprocessor, keywords, reserved words).
const KEYWORDS: &[&str] = &[
    "attribute",
    "const",
    "uniform",
    "varying",
    "centroid",
    "break",
    "continue",
    "do",
    "for",
    "while",
    "if",
    "else",
    "in",
    "out",
    "inout",
    "float",
    "int",
    "void",
    "bool",
    "true",
    "false",
    "invariant",
    "discard",
    "return",
    "mat2",
    "mat3",
    "mat4",
    "mat2x2",
    "mat2x3",
    "mat2x4",
    "mat3x2",
    "mat3x3",
    "mat3x4",
    "mat4x2",
    "mat4x3",
    "mat4x4",
    "vec2",
    "vec3",
    "vec4",
    "ivec2",
    "ivec3",
    "ivec4",
    "bvec2",
    "bvec3",
    "bvec4",
    "sampler1D",
    "sampler2D",
    "sampler3D",
    "samplerCube",
    "sampler1DShadow",
    "sampler2DShadow",
    "struct",
    "asm",
    "class",
    "union",
    "enum",
    "typedef",
    "template",
    "this",
    "packed",
    "goto",
    "switch",
    "default",
    "inline",
    "noinline",
    "volatile",
    "public",
    "static",
    "extern",
    "external",
    "interface",
    "long",
    "short",
    "double",
    "half",
    "fixed",
    "unsigned",
    "lowp",
    "mediump",
    "highp",
    "precision",
    "input",
    "output",
    "hvec2",
    "hvec3",
    "hvec4",
    "dvec2",
    "dvec3",
    "dvec4",
    "fvec2",
    "fvec3",
    "fvec4",
    "sampler2DRect",
    "sampler3DRect",
    "sampler2DRectShadow",
    "sizeof",
    "cast",
    "namespace",
    "using",
];
const DIRECTIVES: &[&str] = &[
    "version",
    "define",
    "undef",
    "if",
    "ifdef",
    "ifndef",
    "else",
    "elif",
    "endif",
    "error",
    "pragma",
    "extension",
    "line",
];

/// `GLSLHighlighter`'s rules, in its order (later rules win).
#[must_use]
pub fn highlight() -> Vec<Highlight> {
    let rule = |pattern: String, color: &str, bold: bool| Highlight {
        pattern,
        color: color.into(),
        bold,
    };
    vec![
        rule(
            format!("\\#(?:{})\\b", DIRECTIVES.join("|")),
            "#f9c80e",
            true,
        ),
        rule(format!("\\b(?:{})\\b", KEYWORDS.join("|")), "#f9c80e", true),
        rule("\\bQ[A-Za-z]+\\b".into(), "#f86624", true),
        rule("//[^\\n]*".into(), "#662e9b", false),
        rule("\".*\"".into(), "#ea3546", false),
        rule("\\b[A-Za-z0-9_]+(?=\\()".into(), "#43bccd", false),
        // Multi-line comments, within one line here.
        rule("/\\*.*?\\*/".into(), "#662e9b", false),
    ]
}

/// What an editor event asks of the effect.
#[derive(Debug)]
pub enum Action {
    /// Nothing more
    None,
    /// "Apply": run this program
    Apply(Box<ShaderProgram>),
}

/// The editor's state.
#[derive(Debug, Default)]
pub struct Editor {
    /// The program being edited (`shader_program` of the dialog, a copy)
    pub draft: ShaderProgram,
    new_kind: i64,
    current: String,
    /// The window is open
    pub open: bool,
}

fn code(ids: &Ids, key: &str, source: &str) -> Item {
    Item::TextArea(TextArea {
        id: ids.id(&format!("editor.code.{key}")),
        label: String::new(),
        value: source.to_owned(),
        placeholder: String::new(),
        monospace: true,
        read_only: false,
        stretch: true,
        highlight: highlight(),
    })
}

fn label(text: String) -> Item {
    Item::Label {
        id: String::new(),
        text,
    }
}

fn tool(ids: &Ids, id: &str, text: &str, tooltip: String) -> Item {
    Item::Tool(Tool {
        id: ids.id(id),
        label: text.into(),
        tooltip,
        ..Tool::default()
    })
}

impl Editor {
    /// Edits a copy of `program` (`SetProgram`), showing the main shader.
    pub fn set_program(&mut self, program: &ShaderProgram) {
        self.draft = program.clone();
        "main".clone_into(&mut self.current);
    }

    fn pass_page(ids: &Ids, i: usize, pass: &ShaderPass) -> Page {
        let key = format!("pass{i}");
        let items = match pass.kind {
            PassKind::Buffer => vec![code(ids, &key, &pass.fragment_shader)],
            PassKind::Texture => vec![
                Item::Button {
                    id: ids.id(&format!("editor.texture.{i}")),
                    label: tr("ShaderPassEditor", "Choose texture"),
                },
                label(pass.texture_path.clone()),
            ],
            PassKind::Audio => vec![label(tr(
                "ShaderPassEditor",
                "The audio data will be automatically passed to this shader. Make sure to enabled \"Use audio\" in the effect page.",
            ))],
        };
        Page {
            key: key.clone(),
            title: String::new(),
            header: vec![
                label(format!("iChannel{i}")),
                tool(ids, &format!("editor.close.{i}"), "\u{2715}", String::new()),
            ],
            items,
            disabled: false,
        }
    }

    fn pages(&self, ids: &Ids) -> Vec<Page> {
        let c = "NewShaderPassTabHeader";
        let mut pages = vec![Page {
            key: "add".into(),
            title: String::new(),
            header: vec![
                Item::Combo(Combo {
                    id: ids.id("editor.new_type"),
                    label: String::new(),
                    options: vec![tr(c, "Texture"), tr(c, "Audio"), tr(c, "Buffer")],
                    value: self.new_kind,
                    tooltip: String::new(),
                }),
                tool(ids, "editor.add", "+", String::new()),
            ],
            items: Vec::new(),
            disabled: true,
        }];
        for (i, pass) in self.draft.passes.iter().enumerate() {
            pages.push(Self::pass_page(ids, i, pass));
        }
        pages.push(Page {
            key: "main".into(),
            title: String::new(),
            header: vec![label(tr("GLSLCodeEditor", "Main shader"))],
            items: vec![code(ids, "main", &self.draft.main_pass.fragment_shader)],
            disabled: false,
        });
        pages
    }

    /// The window, with `log` in the log label.
    #[must_use]
    pub fn window(&self, ids: &Ids, log: &str) -> Window {
        let c = "GLSLCodeEditor";
        let help = |id: &str| tool(ids, id, "?", String::new());
        let items = vec![
            Item::Tabs(Tabs {
                id: ids.id("editor.files"),
                pages: self.pages(ids),
                current: self.current.clone(),
                stretch: true,
                position: String::new(),
                ..Tabs::default()
            }),
            Item::Panel(Panel {
                horizontal: true,
                items: vec![
                    label(tr(c, "#version ")),
                    Item::Text {
                        id: ids.id("editor.version"),
                        label: String::new(),
                        value: self.draft.version.clone(),
                        placeholder: String::new(),
                        tooltip: String::new(),
                    },
                    help("editor.help_versions"),
                    help("editor.help_shaders"),
                    Item::Button {
                        id: ids.id("editor.apply"),
                        label: tr(c, "Apply"),
                    },
                ],
                ..Panel::default()
            }),
            Item::Label {
                id: ids.id("editor.logs"),
                text: log.to_owned(),
            },
        ];
        Window {
            id: ids.id(WINDOW),
            title: tr(c, "Shader editor"),
            modal: false,
            width: 720,
            height: 640,
            form: Form { items },
        }
    }

    /// (Re)opens the window.
    pub fn show(&mut self, ui: &mut dyn UiCtx, log: &str) {
        let ids = ui.ids().clone();
        if self.open {
            ui.close_window(&ids.id(WINDOW));
        }
        ui.open_window(self.window(&ids, log));
        // NewShaderPassTabHeader is disabled with four passes.
        ui.update(Update::enabled("editor.add", self.draft.passes.len() < 4));
        self.open = true;
    }

    /// An event of the window (`item` without the `editor.` prefix).
    pub fn on_event(&mut self, item: &str, event: &Event, ui: &mut dyn UiCtx, log: &str) -> Action {
        let text = || event.value_str().unwrap_or_default().to_owned();
        if let Some(key) = item.strip_prefix("code.") {
            if key == "main" {
                self.draft.main_pass.fragment_shader = text();
            } else if let Some(p) = key
                .strip_prefix("pass")
                .and_then(|i| i.parse::<usize>().ok())
                .and_then(|i| self.draft.passes.get_mut(i))
            {
                p.fragment_shader = text();
            }
            return Action::None;
        }
        if let Some(i) = item
            .strip_prefix("close.")
            .and_then(|i| i.parse::<usize>().ok())
        {
            if i < self.draft.passes.len() {
                self.draft.passes.remove(i);
                "main".clone_into(&mut self.current);
                self.show(ui, log);
            }
            return Action::None;
        }
        if let Some(i) = item
            .strip_prefix("texture.")
            .and_then(|i| i.parse::<usize>().ok())
        {
            let filter = format!(
                "{} (*.png *.jpg *.bmp)",
                tr("ShaderPassEditor", "Image Files")
            );
            let picked = ui.pick_file(&FileDialog {
                title: tr("ShaderPassEditor", "Open Image"),
                filter,
                ..FileDialog::default()
            });
            if let Some(path) = picked
                && let Some(p) = self.draft.passes.get_mut(i)
            {
                p.texture_path = path.to_string_lossy().into_owned();
                self.current = format!("pass{i}");
                self.show(ui, log);
            }
            return Action::None;
        }
        match item {
            "files" if event.event == "current" => {
                if let Some(k) = event.key.as_deref() {
                    k.clone_into(&mut self.current);
                }
            }
            "new_type" => self.new_kind = event.value_int().unwrap_or(0),
            "add" if self.draft.passes.len() < 4 => {
                self.draft
                    .passes
                    .push(ShaderPass::new(PassKind::from_index(self.new_kind)));
                self.current = format!("pass{}", self.draft.passes.len() - 1);
                self.show(ui, log);
            }
            "version" => self.draft.version = text(),
            "apply" => return Action::Apply(Box::new(self.draft.clone())),
            "help_versions" => ui.open_url(&format!("{README}#versions")),
            "help_shaders" => ui.open_url(&format!("{README}#shaders")),
            _ => {}
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_rules_follow_the_cpp_order() {
        let rules = highlight();
        assert_eq!(rules.len(), 7);
        assert!(rules[1].pattern.contains("sampler2D") && rules[1].bold);
        assert_eq!(rules[3].color, "#662e9b");
    }

    #[test]
    fn pages_list_passes_between_add_and_main() {
        let mut e = Editor::default();
        let mut p = ShaderProgram::default();
        p.passes.push(ShaderPass::new(PassKind::Audio));
        e.set_program(&p);
        let w = e.window(&Ids::new("x."), "");
        let Item::Tabs(tabs) = &w.form.items[0] else {
            panic!("tabs first");
        };
        let keys: Vec<_> = tabs.pages.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["add", "pass0", "main"]);
        assert_eq!(tabs.current, "main");
    }
}
