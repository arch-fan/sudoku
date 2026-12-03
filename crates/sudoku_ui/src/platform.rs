//! The few things that differ per target: where saves live, the preferred
//! language, browser chrome color and safe-area insets.

use crate::i18n::Lang;

/// Kinds of haptic feedback, from a tick to an alert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Haptic {
    /// A digit placed or a control toggled.
    Light,
    /// A row, column or box completed.
    Medium,
    /// A mistake or a lost game.
    Error,
    /// A won game.
    Success,
}

impl Haptic {
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn name(self) -> &'static str {
        match self {
            Haptic::Light => "light",
            Haptic::Medium => "medium",
            Haptic::Error => "error",
            Haptic::Success => "success",
        }
    }
}

/// Insets (CSS px) of the notch, Dynamic Island, home indicator and rounded
/// corners: content should stay inside them.
#[derive(Clone, Copy, Debug, Default)]
pub struct SafeArea {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
    /// The display's corner radius, or 0 when unknown / square.
    pub corner_radius: f32,
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use super::*;
    use std::path::PathBuf;

    fn save_path() -> Option<PathBuf> {
        Some(dirs::data_dir()?.join("Sudoku").join("save.json"))
    }

    pub fn read_save() -> Option<String> {
        std::fs::read_to_string(save_path()?).ok()
    }

    pub fn write_save(json: &str) {
        let Some(path) = save_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Write-then-rename so a crash never leaves a half-written save.
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    /// Sets aside a save that couldn't be read in full, next to the real one.
    pub fn backup_save(json: &str) {
        if let Some(path) = save_path() {
            let _ = std::fs::write(path.with_extension("json.bak"), json);
        }
    }

    pub fn preferred_lang() -> Lang {
        std::env::var("LANG").map(|l| Lang::from_tag(&l)).unwrap_or_default()
    }

    pub fn set_chrome_color(_rgb: u32) {}

    pub fn safe_area() -> SafeArea {
        SafeArea::default()
    }

    pub fn has_haptics() -> bool {
        false
    }

    pub fn haptic(_kind: Haptic) {}

    pub fn reduce_motion() -> bool {
        false
    }

    pub fn has_wake_lock() -> bool {
        false
    }

    pub fn keep_awake(_on: bool) {}
}

#[cfg(target_family = "wasm")]
mod imp {
    use super::*;

    const KEY: &str = "sudoku.save.v1";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read_save() -> Option<String> {
        storage()?.get_item(KEY).ok()?
    }

    pub fn write_save(json: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(KEY, json);
        }
    }

    /// Sets aside a save that couldn't be read in full, next to the real one.
    pub fn backup_save(json: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(&format!("{KEY}.bak"), json);
        }
    }

    pub fn preferred_lang() -> Lang {
        web_sys::window()
            .and_then(|w| w.navigator().language())
            .map(|l| Lang::from_tag(&l))
            .unwrap_or_default()
    }

    /// Matches the browser / status bar UI to the current theme.
    ///
    /// `theme-color` drives Android and desktop PWAs. Safari 26 ignores it and tints
    /// its Liquid Glass bars from the page background instead, so both `<html>` and
    /// `<body>` get the color: the strip behind Safari's floating toolbar (outside
    /// the canvas) is painted by `<html>`.
    pub fn set_chrome_color(rgb: u32) {
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
        let hex = format!("#{rgb:06x}");
        if let Ok(Some(meta)) = doc.query_selector("meta[name=theme-color]") {
            let _ = meta.set_attribute("content", &hex);
        }
        let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
        let scheme = if r * 299 + g * 587 + b * 114 > 128_000 { "light" } else { "dark" };
        if let Some(root) = doc.document_element().and_then(|e| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(e).ok()) {
            let _ = root.style().set_property("background", &hex);
            let _ = root.style().set_property("color-scheme", scheme);
        }
        if let Some(body) = doc.body() {
            let _ = body.style().set_property("background", &hex);
        }
    }

    /// Safe-area insets in CSS px, published by index.html.
    pub fn safe_area() -> SafeArea {
        let read = |name: &str| -> f32 {
            web_sys::window()
                .and_then(|w| js_sys::Reflect::get(&w, &name.into()).ok())
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32
        };
        SafeArea {
            top: read("__safeTop"),
            right: read("__safeRight"),
            bottom: read("__safeBottom"),
            left: read("__safeLeft"),
            corner_radius: read("__cornerRadius"),
        }
    }

    /// Calls a helper function index.html puts on `window`.
    fn call_js(name: &str, arg: &wasm_bindgen::JsValue) -> Option<wasm_bindgen::JsValue> {
        use wasm_bindgen::JsCast;
        let window = web_sys::window()?;
        let f = js_sys::Reflect::get(&window, &name.into()).ok()?.dyn_into::<js_sys::Function>().ok()?;
        f.call1(&window, arg).ok()
    }

    fn js_flag(name: &str) -> bool {
        web_sys::window()
            .and_then(|w| js_sys::Reflect::get(&w, &name.into()).ok())
            .is_some_and(|v| v.is_truthy())
    }

    /// True on touch devices with the Vibration API (Android). iOS has no web
    /// haptics API, so the setting is hidden there.
    pub fn has_haptics() -> bool {
        js_flag("__hasHaptics")
    }

    /// Vibrates; does nothing where [`has_haptics`] is false.
    pub fn haptic(kind: Haptic) {
        call_js("__haptic", &kind.name().into());
    }

    /// The system asks for less animation (`prefers-reduced-motion`).
    pub fn reduce_motion() -> bool {
        js_flag("__reduceMotion")
    }

    pub fn has_wake_lock() -> bool {
        js_flag("__hasWakeLock")
    }

    thread_local! {
        static AWAKE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }

    /// Screen Wake Lock: keeps the display on while `on`. Cheap to call every
    /// frame; only changes reach the browser.
    pub fn keep_awake(on: bool) {
        if AWAKE.with(|a| a.replace(Some(on))) != Some(on) {
            call_js("__keepAwake", &on.into());
        }
    }
}

pub use imp::*;
