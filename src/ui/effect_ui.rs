//! [`UiCtx`] for effects: scopes their item ids and forwards updates, windows and dialogs to
//! OpenRGB.

use crate::state::State;
use effects_core::{Ids, Services, UiCtx};
use openrgb_plugin::Host;
use openrgb_plugin::ui::{FileDialog, Image, Update, Window};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// The context an effect's `on_ui` runs with.
pub struct EffectUi {
    host: Host,
    ids: Ids,
    settings_dir: Option<PathBuf>,
    services: Services,
    windows: Arc<Mutex<Vec<String>>>,
    updates: Vec<Update>,
    rebuild: bool,
}

impl EffectUi {
    /// A context for the effect whose ids start with `ids`' prefix.
    pub fn new(state: &State, ids: Ids) -> Self {
        Self {
            host: state.host.clone(),
            ids,
            settings_dir: state.files.as_ref().map(|f| f.root().to_path_buf()),
            services: state.engine.services().clone(),
            windows: Arc::clone(&state.effect_windows),
            updates: Vec::new(),
            rebuild: false,
        }
    }

    /// Whether the effect asked for its settings area to be rebuilt.
    pub fn rebuild_requested(&self) -> bool {
        self.rebuild
    }

    /// Sends the collected updates.
    pub fn flush(&mut self) {
        for u in self.updates.drain(..) {
            self.host.update_ui(&u);
        }
    }
}

impl UiCtx for EffectUi {
    fn ids(&self) -> &Ids {
        &self.ids
    }

    fn update(&mut self, mut update: Update) {
        update.id = self.ids.id(&update.id);
        self.updates.push(update);
    }

    fn rebuild(&mut self) {
        self.rebuild = true;
    }

    fn open_window(&mut self, window: Window) {
        {
            let mut list = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
            if !list.contains(&window.id) {
                list.push(window.id.clone());
            }
        }
        self.host.open_window(&window);
    }

    fn close_window(&mut self, id: &str) {
        self.windows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|w| w != id);
        self.host.close_window(id);
    }

    fn pick_file(&mut self, dialog: &FileDialog) -> Option<PathBuf> {
        self.host.pick_file(dialog)
    }

    fn open_url(&mut self, url: &str) {
        self.host.open_url(url);
    }

    fn settings_dir(&self) -> Option<PathBuf> {
        self.settings_dir.clone()
    }

    fn show_image(&mut self, id: &str, image: &Image) {
        self.host.show_image(&self.ids.id(id), image);
    }

    fn services(&self) -> Option<Services> {
        Some(self.services.clone())
    }

    fn audio_devices(&self) -> Vec<String> {
        self.services.audio_devices()
    }
}
