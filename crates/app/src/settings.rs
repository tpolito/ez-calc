//! App settings: a GPUI global, persisted as JSON in the config dir
//! (`~/.config/ez-calc/settings.json`, `~/Library/Application Support/ez-calc/settings.json`).

use gpui_kit::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    const ALL: [(Appearance, &'static str); 3] =
        [(Self::System, "System"), (Self::Light, "Light"), (Self::Dark, "Dark")];

    fn label(self) -> &'static str {
        Self::ALL.iter().find(|(a, _)| *a == self).map(|(_, l)| *l).unwrap_or("System")
    }

    fn from_label(s: &str) -> Self {
        Self::ALL.iter().find(|(_, l)| *l == s).map(|(a, _)| *a).unwrap_or_default()
    }
}

/// Sentinel for "use the theme's monospace font".
pub const DEFAULT_FONT: &str = "Default";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub appearance: Appearance,
    /// `None` = theme default monospace font.
    pub font_family: Option<String>,
    pub font_size: f32,
    pub line_numbers: bool,
    /// Vim keybindings in the editor (Normal/Insert/Visual modes).
    pub vim_mode: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self { appearance: Appearance::System, font_family: None, font_size: 15.0, line_numbers: true, vim_mode: false }
    }
}

impl Global for AppSettings {}

/// Installed font families, collected once at startup.
struct FontFamilies(Vec<SharedString>);
impl Global for FontFamilies {}

impl AppSettings {
    fn path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("ez-calc").join("settings.json")
    }

    fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let path = Self::path();
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, serde_json::to_string_pretty(self).unwrap_or_default()));
        if let Err(e) = result {
            eprintln!("ez-calc: failed to save settings to {}: {e}", path.display());
        }
    }

    pub fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// Mutate, persist, and re-apply settings.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut Self)) {
        f(cx.global_mut::<Self>());
        cx.global::<Self>().save();
        apply_appearance(None, cx);
        cx.refresh_windows();
    }

    pub fn font_family(&self, cx: &App) -> SharedString {
        match &self.font_family {
            Some(f) => f.clone().into(),
            None => gpui_kit::component::ActiveTheme::theme(cx).mono_font_family.clone(),
        }
    }
}

pub fn init(cx: &mut App) {
    cx.set_global(AppSettings::load());
    let mut fonts = cx.text_system().all_font_names();
    fonts.sort_by_key(|f| f.to_lowercase());
    fonts.dedup();
    cx.set_global(FontFamilies(fonts.into_iter().map(Into::into).collect()));
    apply_appearance(None, cx);
}

/// Apply the light/dark choice. With `System`, follow the window's appearance.
pub fn apply_appearance(window: Option<&mut Window>, cx: &mut App) {
    match AppSettings::get(cx).appearance {
        Appearance::System => Theme::sync_system_appearance(window, cx),
        Appearance::Light => Theme::change(ThemeMode::Light, window, cx),
        Appearance::Dark => Theme::change(ThemeMode::Dark, window, cx),
    }
}

/// The settings panel content (shown inside a dialog).
pub fn settings_panel(cx: &App) -> Settings {
    let appearance_options =
        Appearance::ALL.iter().map(|(_, l)| (SharedString::from(*l), SharedString::from(*l))).collect();

    let mut font_options = vec![(SharedString::from(DEFAULT_FONT), SharedString::from(DEFAULT_FONT))];
    font_options.extend(cx.global::<FontFamilies>().0.iter().map(|f| (f.clone(), f.clone())));

    Settings::new("ez-calc-settings").sidebar_width(px(150.)).pages(vec![SettingPage::new("General").default_open(true).groups(vec![
        SettingGroup::new().items(vec![
            SettingItem::new(
                "Theme",
                SettingField::dropdown(
                    appearance_options,
                    |cx: &App| AppSettings::get(cx).appearance.label().into(),
                    |val: SharedString, cx: &mut App| {
                        AppSettings::update(cx, |s| s.appearance = Appearance::from_label(&val))
                    },
                )
                .default_value(SharedString::from("System")),
            )
            .description("Light, dark, or follow the system."),
            SettingItem::new(
                "Line numbers",
                SettingField::switch(
                    |cx: &App| AppSettings::get(cx).line_numbers,
                    |val: bool, cx: &mut App| AppSettings::update(cx, |s| s.line_numbers = val),
                )
                .default_value(true),
            ),
            SettingItem::new(
                "Vim mode",
                SettingField::switch(
                    |cx: &App| AppSettings::get(cx).vim_mode,
                    |val: bool, cx: &mut App| AppSettings::update(cx, |s| s.vim_mode = val),
                )
                .default_value(false),
            )
            .description("Vim keybindings: Normal, Insert and Visual modes."),
            SettingItem::new(
                "Font family",
                SettingField::scrollable_dropdown(
                    font_options,
                    |cx: &App| {
                        AppSettings::get(cx).font_family.clone().unwrap_or(DEFAULT_FONT.into()).into()
                    },
                    |val: SharedString, cx: &mut App| {
                        AppSettings::update(cx, |s| {
                            s.font_family = (val != DEFAULT_FONT).then(|| val.to_string())
                        })
                    },
                )
                .default_value(SharedString::from(DEFAULT_FONT)),
            ),
            SettingItem::new(
                "Font size",
                SettingField::number_input(
                    NumberFieldOptions { min: 8.0, max: 48.0, step: 1.0 },
                    |cx: &App| AppSettings::get(cx).font_size as f64,
                    |val: f64, cx: &mut App| AppSettings::update(cx, |s| s.font_size = val as f32),
                )
                .default_value(15.0),
            ),
        ]),
    ])])
}
