//! A community plugin's settings tab as the Settings window holds it.
//!
//! A plugin does not draw: it describes its tab as rows (`scoria-plugin`'s
//! `settings` interface, after Obsidian's `PluginSettingTab` and `Setting`),
//! and Settings draws them with the controls every other tab uses. These are
//! the same rows in shapes of the app's own, so the panel is built the same
//! way with the `plugins` feature off, when there are simply no such tabs.
//! A control that is used is told to the workspace as a [`PluginValue`]; the
//! workspace tells the plugin, asks it for its rows again and hands them
//! back, so a row can depend on another's value.

use std::collections::BTreeSet;
use std::sync::Mutex;

/// The most plugin ids kept for the life of the process: see [`interned`].
const MAX_INTERNED: usize = 256;

/// A plugin id as a `&'static str`, which is what [`crate::settings::Tab`]
/// carries (it is `Copy`, and compared on every render). Only an id of the
/// shape the host accepts is kept, each one once and at most
/// [`MAX_INTERNED`] of them, so what is never freed is bounded by the plugin
/// folders a session meets.
pub fn interned(id: &str) -> Option<&'static str> {
    static IDS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let valid = !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if !valid {
        return None;
    }
    let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = ids.get(id) {
        return Some(kept);
    }
    if ids.len() >= MAX_INTERNED {
        return None;
    }
    let kept: &'static str = Box::leak(id.to_string().into_boxed_str());
    ids.insert(kept);
    Some(kept)
}

/// One plugin's tab.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginTab {
    pub plugin: &'static str,
    /// The manifest's name, which titles the tab.
    pub name: String,
    /// Whether the manifest grants `pluginData`: without it a setting has
    /// nowhere to be kept.
    pub keeps_data: bool,
    /// The rows, or why the plugin could not give them.
    pub rows: Result<Vec<PluginRow>, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PluginRow {
    /// Names the row's control to the plugin; empty on a row without one.
    pub id: String,
    pub name: String,
    pub desc: String,
    pub heading: bool,
    pub disabled: bool,
    pub control: PluginControl,
}

// Built from the host's rows, so by nothing when the host is compiled out.
#[cfg_attr(not(feature = "plugins"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq)]
pub enum PluginControl {
    None,
    Toggle(bool),
    Text {
        value: String,
        placeholder: String,
        /// Obsidian's `addTextArea` rather than `addText`.
        area: bool,
    },
    Dropdown {
        /// Each option's value and the label shown for it.
        options: Vec<(String, String)>,
        value: String,
    },
    Slider {
        min: f64,
        max: f64,
        step: f64,
        value: f64,
    },
    Button {
        text: String,
        cta: bool,
        warning: bool,
    },
}

/// What a control was set to.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginValue {
    Toggle(bool),
    Text(String),
    Dropdown(String),
    Slider(f64),
    Click,
}

/// The most cells a slider's track is cut into.
const MAX_CELLS: usize = 60;

/// The values a slider's track offers, one per cell, lowest first: every
/// step while they fit, else [`MAX_CELLS`] of them spread over the range,
/// each still one of the slider's own steps. The Settings sliders are
/// tracks of cells to click, not a thumb to drag.
pub fn slider_cells(min: f64, max: f64, step: f64) -> Vec<f64> {
    if !(min < max && step > 0.0) || !(max - min).is_finite() {
        return vec![min];
    }
    let steps = ((max - min) / step).round().max(1.0) as usize;
    let cells = steps.min(MAX_CELLS);
    (0..=cells)
        .map(|cell| {
            let nth = (cell as f64 * steps as f64 / cells as f64).round();
            (min + nth * step).min(max)
        })
        .collect()
}

/// A slider's value as its row shows it: at most four decimals, none of
/// them trailing zeros, so `0.30000000000000004` reads `0.3`.
pub fn shown_number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" | "" => "0".to_string(),
        text => text.to_string(),
    }
}

/// The label a dropdown shows for `value`: its option's, or the value
/// itself when the plugin stores one it no longer offers.
pub fn dropdown_label<'a>(options: &'a [(String, String)], value: &'a str) -> &'a str {
    options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, label)| label.as_str())
        .unwrap_or(value)
}

#[cfg(feature = "plugins")]
mod host {
    use super::*;
    use crate::open_link::shown;
    use scoria_plugin::settings::{Control, Setting, Value};

    impl PluginTab {
        /// The host's tab in the panel's shapes; `None` for a plugin whose
        /// id cannot be kept (see [`interned`]).
        pub fn of(tab: scoria_plugin::SettingTab) -> Option<PluginTab> {
            Some(PluginTab {
                plugin: interned(&tab.plugin)?,
                // The labels a plugin or its manifest wrote are drawn with
                // nothing in them that shows as something else
                // (`workspace::plugin_text`); a value is the plugin's data
                // and goes back to it as it came.
                name: shown(&tab.name),
                keeps_data: tab.keeps_data,
                rows: tab
                    .settings
                    .map(|rows| rows.into_iter().map(PluginRow::of).collect()),
            })
        }
    }

    impl PluginRow {
        fn of(setting: Setting) -> PluginRow {
            let control = match setting.control {
                Control::None => PluginControl::None,
                Control::Toggle(on) => PluginControl::Toggle(on),
                Control::Text(text) => PluginControl::Text {
                    value: text.value,
                    placeholder: text.placeholder,
                    area: false,
                },
                Control::TextArea(text) => PluginControl::Text {
                    value: text.value,
                    placeholder: text.placeholder,
                    area: true,
                },
                Control::Dropdown(dropdown) => PluginControl::Dropdown {
                    options: dropdown
                        .options
                        .into_iter()
                        .map(|o| (o.value, shown(&o.display)))
                        .collect(),
                    value: dropdown.value,
                },
                Control::Slider(slider) => PluginControl::Slider {
                    min: slider.min,
                    max: slider.max,
                    step: slider.step,
                    value: slider.value,
                },
                Control::Button(button) => PluginControl::Button {
                    text: shown(&button.text),
                    cta: button.cta,
                    warning: button.warning,
                },
            };
            PluginRow {
                id: setting.id,
                name: shown(&setting.name),
                desc: setting.desc,
                heading: setting.heading,
                disabled: setting.disabled,
                control,
            }
        }
    }

    impl From<PluginValue> for Value {
        fn from(value: PluginValue) -> Value {
            match value {
                PluginValue::Toggle(on) => Value::Toggle(on),
                PluginValue::Text(text) => Value::Text(text),
                PluginValue::Dropdown(picked) => Value::Dropdown(picked),
                PluginValue::Slider(n) => Value::Slider(n),
                PluginValue::Click => Value::Click,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plugin_id_is_kept_and_each_one_once() {
        let a = interned("word-count").expect("kept");
        let b = interned("word-count").expect("kept");
        assert!(std::ptr::eq(a, b));
        for id in ["", "a b", "../x", "a:b", &"x".repeat(65)] {
            assert_eq!(interned(id), None, "{id}");
        }
    }

    #[test]
    fn a_slider_track_is_its_steps_or_sixty_of_them() {
        assert_eq!(slider_cells(0.0, 2.0, 0.5), [0.0, 0.5, 1.0, 1.5, 2.0]);
        // The last step is the maximum even when the step does not divide.
        assert_eq!(slider_cells(0.0, 1.0, 0.4), [0.0, 0.4, 0.8, 1.0]);
        let long = slider_cells(0.0, 1000.0, 1.0);
        assert_eq!(long.len(), MAX_CELLS + 1);
        assert_eq!((long[0], long[MAX_CELLS]), (0.0, 1000.0));
        assert!(long.iter().all(|v| v.fract() == 0.0), "{long:?}");
        assert!(long.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(slider_cells(1.0, 1.0, 0.0), [1.0]);
    }

    #[test]
    fn a_number_is_shown_without_float_noise() {
        assert_eq!(shown_number(0.1 + 0.2), "0.3");
        assert_eq!(shown_number(7.5), "7.5");
        assert_eq!(shown_number(200.0), "200");
        assert_eq!(shown_number(-0.00001), "0");
    }

    #[test]
    fn a_dropdown_shows_its_options_label_or_the_stored_value() {
        let options = vec![("words".to_string(), "Words".to_string())];
        assert_eq!(dropdown_label(&options, "words"), "Words");
        assert_eq!(dropdown_label(&options, "lines"), "lines");
    }
}
