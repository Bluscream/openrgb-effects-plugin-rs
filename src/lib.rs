//! OpenRGB Effects plugin, rewritten in Rust. The effects live in `openrgb-effects-core`;
//! this crate is the OpenRGB side: the tab, devices, persistence and platform inputs.

use openrgb_plugin::{Host, LogLevel, Plugin, PluginInfo, export_plugin};

/// The plugin instance OpenRGB loads.
#[derive(Default)]
struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn info(&self) -> PluginInfo {
        // Same name and description as the C++ plugin: OpenRGB keys profile data and the
        // enabled flag by them, so existing profiles load into this drop-in replacement.
        PluginInfo {
            description: "Provides a variety of custom effects".into(),
            version: concat!(env!("CARGO_PKG_VERSION"), " (Rust)").into(),
            url: "https://github.com/Bluscream/openrgb-effects-plugin-rs".into(),
            tab_label: "Effects".into(),
            protocol_version: 2,
            live_events: true,
            ..PluginInfo::new("EffectsPluginRs", "OpenRGB Effects Plugin")
        }
    }

    fn load(&self, host: Host) {
        host.log(
            LogLevel::Info,
            format!(
                "[EffectsPluginRs] {} effects registered",
                effects_core::registry::all().len()
            ),
        );
    }
}

export_plugin!(EffectsPlugin);
