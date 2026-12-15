//! The brand styles: loads the tokens (`ui_kit::tokens`, light, dark, high
//! contrast), the stylesheets, the accent CSS, bundled fonts and the saved appearance.
//!
//! Sibling edges: none.

use super::*;

/// The stylesheets in the order they are loaded; all are in the gresource.
/// They share one priority (`APPLICATION`), so a later one wins an equal
/// rule: `style.css` (the windows; libadwaita loads it itself from the
/// resource base path), then `ui-kit.css` (the shared widgets), `files-ui.css`
/// (the Files area) and `wave-c.css` (the pages of redesign wave C). Colours
/// come from the token provider (`palette_css`, `APPLICATION + 1`, so it
/// replaces `style.css`'s fallbacks) and the accent from the provider above
/// the user's own (`accent_css`, `USER + 1`).
pub(crate) const STYLESHEETS: &[&str] = &[
    "style.css",
    "ui-kit.css",
    "files-ui.css",
    "wave-c.css",
    "home.css",
    "audit-c.css",
];

/// A token's colour in the current style, for widgets that draw themselves
/// (the link glyph, the battery ring). Unknown names are opaque grey.
pub(crate) fn token_color(name: &str) -> gtk::gdk::RGBA {
    let dark = adw::StyleManager::default().is_dark();
    crate::window::ui_kit::tokens::resolve(name, dark, false)
        .and_then(|value| gtk::gdk::RGBA::parse(value).ok())
        .unwrap_or(gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 1.0))
}

/// The CSS for one style: the one token set (`ui_kit::tokens`), light, dark
/// or high contrast.
pub(super) fn palette_css(dark: bool, modern: bool, contrast: bool) -> String {
    crate::window::ui_kit::tokens::css(dark, modern, contrast)
}

/// The accent part of the palette (see `tokens::accent_css`).
pub(super) fn accent_css(dark: bool, modern: bool, contrast: bool) -> String {
    crate::window::ui_kit::tokens::accent_css(dark, modern, contrast)
}

/// Whether the running GTK parses CSS custom properties (`:root { --x: }`,
/// GTK 4.16 with libadwaita 1.6). Older ones (Ubuntu 24.04: GTK 4.14,
/// libadwaita 1.5) get the `@define-color` names alone.
pub(crate) fn modern_css() -> bool {
    adw::minor_version() >= 6
}

/// The system accent colour as `#rrggbb`, where libadwaita 1.6+ reports one
/// (read as a property: the build floor is 1.5). `None` is the fallback blue.
fn system_accent(manager: &adw::StyleManager) -> Option<String> {
    manager.find_property("accent-color-rgba")?;
    let rgba = manager.property::<gtk::gdk::RGBA>("accent-color-rgba");
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        channel(rgba.red()),
        channel(rgba.green()),
        channel(rgba.blue())
    ))
}

thread_local! {
    /// Repaints the palette and the accent: set by [`install_brand_styles`].
    static RELOAD: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// Loads the palette and the accent again, after the accent choice changed
/// (`ui_kit::accent::set_choice`).
pub(crate) fn reload_styles() {
    RELOAD.with(|slot| {
        if let Some(reload) = slot.borrow().as_ref() {
            reload();
        }
    });
}

/// Loads the palette for the current style and keeps it in step: light,
/// dark or high contrast, as the system or the Appearance setting changes.
pub(super) fn install_brand_styles() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let modern = modern_css();
    let palette = gtk::CssProvider::new();
    // Above `style.css`, whose token fallbacks this replaces.
    gtk::style_context_add_provider_for_display(
        &display,
        &palette,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    // The rest of the stylesheets, in `STYLESHEETS` order.
    for name in STYLESHEETS.iter().skip(1) {
        let sheet = gtk::CssProvider::new();
        sheet.load_from_resource(&format!("/derx06/desklink/com/{name}"));
        gtk::style_context_add_provider_for_display(
            &display,
            &sheet,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    let accent = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &accent,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
    );
    let density = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &density,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 2,
    );
    let update = move |manager: &adw::StyleManager| {
        density.load_from_string(if crate::window::ui_kit::accent::load_compact() {
            crate::window::ui_kit::accent::COMPACT_CSS
        } else {
            ""
        });
        let (dark, contrast) = (manager.is_dark(), manager.is_high_contrast());
        crate::window::ui_kit::tokens::set_system_accent(system_accent(manager));
        palette.load_from_string(&palette_css(dark, modern, contrast));
        accent.load_from_string(&accent_css(dark, modern, contrast));
    };
    let manager = adw::StyleManager::default();
    manager.set_color_scheme(appearance_scheme(&load_appearance()));
    crate::window::ui_kit::accent::set_choice(&crate::window::ui_kit::accent::load());
    crate::window::ui_kit::tokens::set_theme(crate::window::ui_kit::accent::load_theme());
    update(&manager);
    let update = std::rc::Rc::new(update);
    RELOAD.with(|slot| {
        let update = update.clone();
        *slot.borrow_mut() = Some(Box::new(move || update(&adw::StyleManager::default())));
    });
    manager.connect_dark_notify({
        let update = update.clone();
        move |manager| update(manager)
    });
    manager.connect_high_contrast_notify({
        let update = update.clone();
        move |manager| update(manager)
    });
    if manager.find_property("accent-color-rgba").is_some() {
        manager.connect_notify_local(Some("accent-color-rgba"), move |manager, _| update(manager));
    }
    // Xfce, MATE and Cinnamon go dark through the GTK theme alone.
    crate::theme_hint::follow(|| {
        if load_appearance() == "system" {
            adw::StyleManager::default().set_color_scheme(appearance_scheme("system"));
        }
    });
}

/// Makes the bundled JetBrains Mono (SIL OFL 1.1, licence beside it in the
/// resources) available to this process, for `.mono` text. Fontconfig needs
/// a file, so the font is copied once into DeskLink's cache directory.
pub(super) fn register_bundled_fonts() {
    // JetBrains Mono for `.mono`; Fraunces (the display serif of Home's device
    // name, SIL OFL 1.1 as well) for the name only.
    // Geist (UI), Geist Mono (labels) and Instrument Serif (page titles) are the
    // theme fonts; if one fails to register, the CSS stacks fall back.
    for file in [
        "JetBrainsMono.ttf",
        "Fraunces.ttf",
        "Geist-Regular.ttf",
        "Geist-Medium.ttf",
        "Geist-SemiBold.ttf",
        "GeistMono-Regular.ttf",
        "GeistMono-Medium.ttf",
        "InstrumentSerif-Regular.ttf",
        "InstrumentSerif-Italic.ttf",
    ] {
        register_font(file);
    }
}

fn register_font(file_name: &str) {
    #[link(name = "fontconfig")]
    extern "C" {
        fn FcConfigAppFontAddFile(
            config: *mut std::ffi::c_void,
            file: *const std::os::raw::c_uchar,
        ) -> std::os::raw::c_int;
    }
    let Ok(bytes) = gio::resources_lookup_data(
        &format!("/derx06/desklink/com/fonts/{file_name}"),
        gio::ResourceLookupFlags::NONE,
    ) else {
        return;
    };
    let Some(dir) = dirs::cache_dir().map(|dir| dir.join("desklink")) else {
        return;
    };
    let path = dir.join(file_name);
    let current = std::fs::metadata(&path).is_ok_and(|meta| meta.len() == bytes.len() as u64);
    if !current
        && (std::fs::create_dir_all(&dir).is_err() || std::fs::write(&path, &*bytes).is_err())
    {
        eprintln!("[UI] Could not cache the bundled font {file_name}");
        return;
    }
    let Ok(file) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else {
        return;
    };
    // SAFETY: a null config means fontconfig's current one; the path is a
    // valid NUL-terminated string that outlives the call, which copies it.
    let added = unsafe { FcConfigAppFontAddFile(std::ptr::null_mut(), file.as_ptr().cast()) };
    if added == 0 {
        eprintln!("[UI] Fontconfig did not accept the bundled font {file_name}");
    }
}

/// Where the Appearance choice is kept: `~/.config/desklink/appearance`.
fn appearance_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("desklink").join("appearance"))
}

/// "system", "light" or "dark".
pub(crate) fn load_appearance() -> String {
    appearance_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| text.trim().to_string())
        .filter(|choice| matches!(choice.as_str(), "light" | "dark"))
        .unwrap_or_else(|| "system".to_string())
}

pub(crate) fn save_appearance(choice: &str) {
    if let Some(path) = appearance_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Atomic: an empty file after a crash read as "system" and silently dropped the person's light or dark choice.
        if let Err(error) = crate::device_links::config::write_private(&path, choice.as_bytes()) {
            eprintln!("[UI] Could not save the appearance: {error}");
        }
    }
}

pub(crate) fn appearance_scheme(choice: &str) -> adw::ColorScheme {
    match choice {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => crate::theme_hint::system_scheme(),
    }
}
