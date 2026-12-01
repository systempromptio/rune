//! The user's accent colour and keyboard focus ring colour. macOS reads `controlAccentColor` and
//! `keyboardFocusIndicatorColor` and follows changes; Windows reads the Settings app's accent
//! palette (`HKCU\...\Explorer\Accent\AccentPalette`, else `DWM\AccentColor`) and follows
//! `UISettings.ColorValuesChanged`; other platforms use macOS's default blue.

use crate::Color;

/// The user's accent colour and the colour of keyboard focus rings, each for a light and a dark
/// appearance. Read it with [`system_accent`], or in a view with [`Cx::accent`](crate::Cx::accent)
/// and [`Cx::focus_color`](crate::Cx::focus_color), which pick the window's appearance and re-run
/// the view when the user picks another accent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemAccent {
    accent: [Color; 2],
    focus: [Color; 2],
}

impl SystemAccent {
    /// macOS's default blue (`#007AFF` light, `#0A84FF` dark) and its focus ring at 50%: what
    /// platforms without an accent setting, and headless runs, report.
    pub const DEFAULT: SystemAccent = SystemAccent::new(
        Color { r: 0.0, g: 0.194_618, b: 1.0, a: 1.0 },
        Color { r: 0.003_035, g: 0.230_74, b: 1.0, a: 1.0 },
    );

    /// An accent in light and dark, with focus rings in the same colour at 50%, as AppKit draws
    /// them. For tests: `Runtime::set_system_accent(SystemAccent::new(..))`.
    pub const fn new(light: Color, dark: Color) -> SystemAccent {
        SystemAccent { accent: [light, dark], focus: [half(light), half(dark)] }
    }

    /// The same accent with focus rings in these colours.
    pub const fn with_focus(self, light: Color, dark: Color) -> SystemAccent {
        SystemAccent { focus: [light, dark], ..self }
    }

    /// The accent colour for a dark or light appearance.
    pub fn accent(&self, dark: bool) -> Color {
        self.accent[dark as usize]
    }

    /// The keyboard focus ring colour for a dark or light appearance.
    pub fn focus(&self, dark: bool) -> Color {
        self.focus[dark as usize]
    }
}

const fn half(c: Color) -> Color {
    Color { r: c.r, g: c.g, b: c.b, a: c.a * 0.5 }
}

impl Default for SystemAccent {
    fn default() -> Self { SystemAccent::DEFAULT }
}

/// The user's accent and focus ring colours. On macOS, the accent picked in System Settings
/// (`NSColor.controlAccentColor` and `keyboardFocusIndicatorColor`), read on the main thread
/// and kept up to date while a window is open; on Windows, the accent picked in Settings >
/// Personalization > Colors (see [`from_windows_palette`]); elsewhere [`SystemAccent::DEFAULT`].
pub fn system_accent() -> SystemAccent {
    #[cfg(target_os = "macos")]
    return mac::current();
    #[cfg(all(target_os = "windows", not(test)))]
    return win::current();
    #[cfg(not(any(target_os = "macos", all(target_os = "windows", not(test)))))]
    SystemAccent::DEFAULT
}

/// The ground a dark appearance draws the accent on (Windows 11's dark `#202020`), and the
/// contrast an accent keeps against its ground (WCAG 2 non-text, 3:1).
#[cfg(any(test, target_os = "windows"))]
const DARK_GROUND: Color = Color { r: 0.014_444, g: 0.014_444, b: 0.014_444, a: 1.0 };
#[cfg(any(test, target_os = "windows"))]
const MIN_CONTRAST: f32 = 3.0;

/// An opaque colour from 8-bit sRGB.
#[cfg(any(test, target_os = "windows"))]
fn rgb8(r: u8, g: u8, b: u8) -> Color {
    let d = |v: u8| crate::color::srgb_decode(v as f32 / 255.0);
    Color { r: d(r), g: d(g), b: d(b), a: 1.0 }
}

/// `HKCU\Software\Microsoft\Windows\DWM\AccentColor`, a DWORD in `0xAABBGGRR` order, as an
/// opaque colour (DWM's alpha byte is not the accent's opacity).
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn from_windows_dword(dword: u32) -> Color {
    let [r, g, b, _] = dword.to_le_bytes();
    rgb8(r, g, b)
}

/// WCAG 2 contrast ratio of two opaque linear colours.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
    a.max(b) / a.min(b)
}

/// `accent` moved in OKLab lightness, keeping its hue and chroma, until it keeps
/// [`MIN_CONTRAST`] on `ground`: lighter on a dark ground, darker on a light one.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn with_contrast(accent: Color, ground: Color) -> Color {
    let step = if ground.luminance() < 0.18 { 0.01 } else { -0.01 };
    let [mut l, a, b, alpha] = accent.to_oklab();
    let mut out = accent;
    while contrast(out, ground) < MIN_CONTRAST && (0.0..=1.0).contains(&(l + step)) {
        l += step;
        out = Color::from_oklab([l, a, b, alpha]);
    }
    out
}

/// One Windows accent for both appearances, as the Settings app's palette would shade it: the
/// accent itself on light (darkened only if it falls under 3:1 on white), and on dark lifted
/// 0.2 in OKLab lightness (about where the palette's `AccentLight2` sits) and kept at 3:1.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn from_windows_accent(accent: Color) -> SystemAccent {
    let [l, a, b, alpha] = accent.to_oklab();
    SystemAccent::new(with_contrast(accent, Color::WHITE), with_contrast(Color::from_oklab([(l + 0.2).min(1.0), a, b, alpha]), DARK_GROUND))
}

/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent\AccentPalette`: eight
/// RGBA swatches, `AccentLight3, Light2, Light1, Accent, AccentDark1, Dark2, Dark3` and one
/// unused, the shades `UISettings.GetColorValue` returns. Light uses `Accent` (or `AccentDark1`
/// under 3:1 on white), dark uses `AccentLight2` as WinUI does, each kept at 3:1 on its ground.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn from_windows_palette(bytes: &[u8]) -> Option<SystemAccent> {
    let swatch = |i: usize| bytes.get(i * 4..i * 4 + 3).map(|c| rgb8(c[0], c[1], c[2]));
    let (light2, accent, dark1) = (swatch(1)?, swatch(3)?, swatch(4)?);
    let light = if contrast(accent, Color::WHITE) >= MIN_CONTRAST { accent } else { with_contrast(dark1, Color::WHITE) };
    Some(SystemAccent::new(light, with_contrast(light2, DARK_GROUND)))
}

/// Starts following accent changes (`NSSystemColorsDidChangeNotification`), once per process:
/// each change rereads the colours and asks every window to redraw, which hands them to its
/// runtime. Main thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn watch() {
    #[cfg(target_os = "macos")]
    mac::watch();
    #[cfg(target_os = "windows")]
    win::watch();
}

#[cfg(all(target_os = "windows", not(test)))]
mod win {
    use super::{SystemAccent, from_windows_accent, from_windows_dword, from_windows_palette};
    use std::sync::{Mutex, OnceLock};
    use windows::UI::ViewManagement::UISettings;

    static CURRENT: Mutex<Option<SystemAccent>> = Mutex::new(None);
    /// Keeps `UISettings` alive for the process so its `ColorValuesChanged` subscription stays.
    static UI_SETTINGS: OnceLock<UISettings> = OnceLock::new();
    static WATCH_STARTED: OnceLock<()> = OnceLock::new();

    pub(super) fn current() -> SystemAccent {
        *CURRENT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(read)
    }

    fn read() -> SystemAccent {
        let user = windows_registry::CURRENT_USER;
        let palette = user.open("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent").and_then(|k| k.get_value("AccentPalette"));
        if let Some(accent) = palette.ok().and_then(|v| from_windows_palette(&v)) { return accent; }
        user.open("Software\\Microsoft\\Windows\\DWM").and_then(|k| k.get_u32("AccentColor"))
            .map_or(SystemAccent::DEFAULT, |dword| from_windows_accent(from_windows_dword(dword)))
    }

    /// Follows `UISettings.ColorValuesChanged` (raised with `WM_SETTINGCHANGE` "ImmersiveColorSet"):
    /// each change rereads the accent and redraws every window, which hands it to its runtime.
    /// Subscribes off the UI thread, as `text_scale` does, so launch never waits on WinRT.
    pub(super) fn watch() {
        WATCH_STARTED.get_or_init(|| {
            std::thread::Builder::new().name("rune-accent".into()).spawn(subscribe).ok();
        });
    }

    fn subscribe() {
        use windows::{Foundation::TypedEventHandler, core::IInspectable};
        let Ok(settings) = UISettings::new() else { return };
        let handler = TypedEventHandler::<UISettings, IInspectable>::new(|_, _| {
            let accent = read();
            let changed = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).replace(accent) != Some(accent);
            if changed { crate::platform::text_scale::redraw_followed(); }
            Ok(())
        });
        if settings.ColorValuesChanged(&handler).is_ok() { UI_SETTINGS.set(settings).ok(); }
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use super::SystemAccent;
    use crate::Color;
    use objc2::{MainThreadMarker, class, msg_send, rc::Retained, runtime::{AnyObject, Bool, Sel}, sel};
    use objc2_foundation::NSString;
    use std::{cell::Cell, rc::Rc, sync::Mutex};

    static CURRENT: Mutex<Option<SystemAccent>> = Mutex::new(None);

    pub(super) fn current() -> SystemAccent {
        let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        if current.is_none() && MainThreadMarker::new().is_some() { *current = Some(read()); }
        current.unwrap_or_default()
    }

    fn read() -> SystemAccent {
        let resolve = |selector: Sel| ["NSAppearanceNameAqua", "NSAppearanceNameDarkAqua"].map(|name| resolve(selector, name));
        let ([Some(light), Some(dark)], focus) = (resolve(sel!(controlAccentColor)), resolve(sel!(keyboardFocusIndicatorColor)))
        else { return SystemAccent::DEFAULT };
        let accent = SystemAccent::new(light, dark);
        match focus {
            [Some(light), Some(dark)] => accent.with_focus(light, dark),
            _ => accent,
        }
    }

    /// `NSColor`'s `selector` as `appearance` draws it, in linear sRGB.
    fn resolve(selector: Sel, appearance: &str) -> Option<Color> {
        let out = Rc::new(Cell::new(None));
        let found = out.clone();
        let read = move || {
            // SAFETY: main thread; NSColor's class colours and sRGB conversion return
            // autoreleased objects or nil, and the component getters return CGFloat.
            unsafe {
                let color: *mut AnyObject = msg_send![class!(NSColor), performSelector: selector];
                if color.is_null() { return; }
                let space: *mut AnyObject = msg_send![class!(NSColorSpace), sRGBColorSpace];
                let srgb: *mut AnyObject = msg_send![color, colorUsingColorSpace: space];
                if srgb.is_null() { return; }
                let [r, g, b, a]: [f64; 4] = [msg_send![srgb, redComponent], msg_send![srgb, greenComponent],
                    msg_send![srgb, blueComponent], msg_send![srgb, alphaComponent]];
                let d = |v: f64| crate::color::srgb_decode(v.clamp(0.0, 1.0) as f32);
                found.set(Some(Color { r: d(r), g: d(g), b: d(b), a: a.clamp(0.0, 1.0) as f32 }));
            }
        };
        // SAFETY: main thread (callers check); `appearanceNamed:` returns nil for unknown names,
        // and the block runs synchronously before `performAsCurrentDrawingAppearance:` returns.
        unsafe {
            let name = NSString::from_str(appearance);
            let appearance: *mut AnyObject = msg_send![class!(NSAppearance), appearanceNamed: &*name];
            let draws: Bool = if appearance.is_null() { Bool::NO }
                else { msg_send![appearance, respondsToSelector: sel!(performAsCurrentDrawingAppearance:)] };
            if draws.as_bool() {
                let block = block2::RcBlock::new(read);
                let _: () = msg_send![appearance, performAsCurrentDrawingAppearance: &*block];
            } else {
                read();
            }
        }
        out.get()
    }

    pub(super) fn watch() {
        thread_local! { static WATCHING: Cell<bool> = const { Cell::new(false) }; }
        if !MainThreadMarker::new().is_some() || WATCHING.replace(true) { return; }
        *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(read());
        let block = block2::RcBlock::new(|_: *mut AnyObject| {
            *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(read());
            // SAFETY: main thread (the observer has no queue, and AppKit posts this there);
            // `windows` is an NSArray of NSWindow, each with a content view or nil.
            unsafe {
                let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
                let windows: *mut AnyObject = msg_send![app, windows];
                let count: usize = msg_send![windows, count];
                for i in 0..count {
                    let window: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                    let view: *mut AnyObject = msg_send![window, contentView];
                    if !view.is_null() { let _: () = msg_send![view, setNeedsDisplay: Bool::YES]; }
                }
            }
        });
        // SAFETY: main thread; the observer lives for the process, so its token is leaked.
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let name = NSString::from_str("NSSystemColorsDidChangeNotification");
            let token: Option<Retained<AnyObject>> = msg_send![&*center, addObserverForName: &*name,
                object: std::ptr::null::<AnyObject>(), queue: std::ptr::null::<AnyObject>(), usingBlock: &*block];
            std::mem::forget(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_macos_blue_with_rings_at_half() {
        let a = SystemAccent::DEFAULT;
        assert_eq!((a.accent(false).hex(), a.accent(true).hex()), ("#007affff".into(), "#0a84ffff".into()));
        assert_eq!((a.focus(false).hex(), a.focus(true).hex()), ("#007aff80".into(), "#0a84ff80".into()));
    }

    #[test]
    fn a_dwm_accent_dword_is_aabbggrr() {
        assert_eq!(from_windows_dword(0xffd7_7800).hex(), "#0078d7ff");
        assert_eq!(from_windows_dword(0x0011_2233).hex(), "#332211ff");
    }

    #[test]
    fn a_windows_accent_keeps_three_to_one_on_its_ground() {
        for dword in [0xffd7_7800, 0xff00_b7c3, 0xff00_ccff, 0xff23_1188, 0xff10_1010, 0xffff_ffff] {
            let a = from_windows_accent(from_windows_dword(dword));
            assert!(contrast(a.accent(false), Color::WHITE) >= MIN_CONTRAST, "{dword:x} light {}", a.accent(false).hex());
            assert!(contrast(a.accent(true), DARK_GROUND) >= MIN_CONTRAST, "{dword:x} dark {}", a.accent(true).hex());
            assert_eq!(a.focus(true).a, 0.5);
        }
        // Windows' default blue already passes on white and is left alone there; on dark it is lifted.
        let blue = from_windows_accent(from_windows_dword(0xffd7_7800));
        assert_eq!(blue.accent(false).hex(), "#0078d7ff");
        assert!(blue.accent(true).luminance() > blue.accent(false).luminance());
    }

    #[test]
    fn the_accent_palette_gives_light_the_accent_and_dark_accent_light2() {
        // Windows' default blue palette, as the registry stores it.
        let palette = [0x99, 0xeb, 0xff, 0x00, 0x4c, 0xc2, 0xff, 0x00, 0x00, 0x91, 0xf8, 0x00, 0x00, 0x78, 0xd4, 0x00,
            0x00, 0x5a, 0x9e, 0x00, 0x00, 0x42, 0x75, 0x00, 0x00, 0x26, 0x42, 0x00, 0xf7, 0x63, 0x0c, 0x00];
        let a = from_windows_palette(&palette).unwrap();
        assert_eq!((a.accent(false).hex(), a.accent(true).hex()), ("#0078d4ff".into(), "#4cc2ffff".into()));
        assert_eq!(a.focus(false).hex(), "#0078d480");
        assert_eq!(from_windows_palette(&palette[..12]), None);
        // A pale accent falls back to AccentDark1, kept at 3:1 on white.
        let mut pale = palette;
        pale[12..15].copy_from_slice(&[0xff, 0xf1, 0x00]);
        assert!(contrast(from_windows_palette(&pale).unwrap().accent(false), Color::WHITE) >= MIN_CONTRAST);
    }
}
