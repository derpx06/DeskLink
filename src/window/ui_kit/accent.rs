//! The accent colour a person picks in Settings > This device > Accent
//! colour: the swatches, the six accent tokens derived from each one for
//! light and dark, and the local preference that keeps the choice.
//!
//! Every swatch is a brand colour; [`tokens`] shifts it (towards black or
//! white, as little as it takes) until the pairs the app draws all read:
//! text on a filled accent 4.5:1 (`dl_on_accent` is white or near black,
//! whichever keeps the swatch closest to its colour), the fill and the
//! button 3:1 on the page and the cards, accent text 4.5:1 on every ground
//! and on the tinted container. "System" has no entry here: it is the
//! default tokens (and the GNOME accent where libadwaita reports one).
//! High contrast ignores the choice (its tokens are fixed at 7:1).
//!
//! The choice is a local preference, `appearance-accent` beside the theme's
//! `appearance` file: never synced, never on the wire.

use std::sync::{Mutex, OnceLock};

/// One swatch: its id (the stored value), its name and its brand colour.
pub(crate) struct Swatch {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) hex: &'static str,
}

/// The eleven choices, in the order Settings and the phone show them. The first
/// is "system": no override.
pub(crate) const SWATCHES: &[Swatch] = &[
    Swatch {
        id: "system",
        name: "System",
        hex: "",
    },
    Swatch {
        id: "ultramarine",
        name: "Ultramarine",
        hex: "#3b47d1",
    },
    Swatch {
        id: "blue",
        name: "Blue",
        hex: "#3584e4",
    },
    Swatch {
        id: "teal",
        name: "Teal",
        hex: "#2190a4",
    },
    Swatch {
        id: "green",
        name: "Green",
        hex: "#3a944a",
    },
    Swatch {
        id: "amber",
        name: "Amber",
        hex: "#c88800",
    },
    Swatch {
        id: "orange",
        name: "Orange",
        hex: "#ed5b00",
    },
    Swatch {
        id: "red",
        name: "Red",
        hex: "#e62d42",
    },
    Swatch {
        id: "pink",
        name: "Pink",
        hex: "#d56199",
    },
    Swatch {
        id: "purple",
        name: "Purple",
        hex: "#9141ac",
    },
    Swatch {
        id: "graphite",
        name: "Graphite",
        hex: "#6f8396",
    },
];

/// The default accent (Ultramarine), whose six tokens are the palette's own.
const DEFAULT_BRAND: &str = "#3b47d1";

/// The tokens a choice replaces, in the order [`tokens`] returns them.
pub(crate) const NAMES: [&str; 6] = [
    "dl_accent",
    "dl_on_accent",
    "dl_accent_text",
    "dl_accent_fill",
    "dl_accent_container",
    "dl_on_accent_container",
];

type Rgb = [f64; 3];

pub(crate) fn parse_hex(hex: &str) -> Rgb {
    let channel =
        |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0)) / 255.0;
    [channel(1), channel(3), channel(5)]
}

pub(crate) fn to_hex(rgb: Rgb) -> String {
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(rgb[0]), c(rgb[1]), c(rgb[2]))
}

fn luminance(rgb: Rgb) -> f64 {
    let linear = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

/// WCAG contrast ratio of two opaque colours.
pub(crate) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub(crate) fn mix(from: Rgb, to: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t)
}

const WHITE: Rgb = [1.0; 3];
const BLACK: Rgb = [0.0; 3];
/// Text on a light accent (an amber button): the palette's own near black.
const DARK_TEXT: Rgb = [0.11, 0.11, 0.11];

/// A ground of the palette, as the tokens define it (never overridden).
fn ground(name: &str, dark: bool) -> Rgb {
    let (_, light, night) = *super::tokens::TOKENS
        .iter()
        .chain(super::tokens::NEUTRAL)
        .find(|(n, _, _)| *n == name)
        .unwrap_or_else(|| panic!("no token {name}"));
    parse_hex(if dark { night } else { light })
}

/// A ground in both looks (the neutral and Mango palettes): an accent must
/// read on either.
fn ground_both(name: &str, dark: bool) -> [Rgb; 2] {
    let mango = super::tokens::MANGO
        .iter()
        .find(|(n, _, _)| *n == name)
        .map_or_else(
            || ground(name, dark),
            |(_, light, night)| parse_hex(if dark { night } else { light }),
        );
    [ground(name, dark), mango]
}

/// Every ground text sits on, in both looks, and the tint.
fn all_grounds(dark: bool, container: Rgb) -> Vec<Rgb> {
    let mut all: Vec<Rgb> = [
        "dl_bg",
        "dl_sidebar",
        "dl_surface",
        "dl_surface_2",
        "dl_panel",
    ]
    .iter()
    .flat_map(|n| ground_both(n, dark))
    .collect();
    all.push(container);
    all
}

/// The colour nearest `base` (shifted towards black or white by 2 % steps,
/// the way of the style first) for which `ok` holds; the last step if none.
fn nearest(base: Rgb, dark: bool, ok: impl Fn(Rgb) -> bool) -> Rgb {
    let ways = if dark { [WHITE, BLACK] } else { [BLACK, WHITE] };
    for step in 0..=50 {
        for way in ways {
            // Tested as the 8-bit colour that is shown.
            let candidate = parse_hex(&to_hex(mix(base, way, f64::from(step) * 0.02)));
            if ok(candidate) {
                return candidate;
            }
        }
    }
    mix(base, ways[0], 1.0)
}

/// sRGB (0..1) to OKLCH: lightness, chroma, hue in degrees.
pub(crate) fn to_oklch(rgb: Rgb) -> (f64, f64, f64) {
    let lin = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb.map(lin);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_9 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lab_l = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
    let bb = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
    (
        lab_l,
        a.hypot(bb),
        bb.atan2(a).to_degrees().rem_euclid(360.0),
    )
}

/// OKLCH to sRGB; the chroma is lowered until the colour is in gamut.
pub(crate) fn from_oklch(l: f64, chroma: f64, hue: f64) -> Rgb {
    let gamma = |c: f64| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    };
    let mut c = chroma;
    loop {
        let (a, b) = (c * hue.to_radians().cos(), c * hue.to_radians().sin());
        let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
        let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
        let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
        let lin = [
            4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
            -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
            -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701 * s_,
        ];
        if c <= 0.0 || lin.iter().all(|v| (-0.0005..=1.0005).contains(v)) {
            return parse_hex(&to_hex(lin.map(gamma)));
        }
        c = (c - 0.002).max(0.0);
    }
}

/// Dark: a tonal accent (Material-3-like, in OKLCH) instead of the light
/// swatch shifted: a lighter, calmer button (about 0.68x the chroma) with
/// dark text on it, a link/selected-label tone, a quiet low-chroma container
/// with light text. The first lightness that keeps each contrast wins.
fn derive_dark(brand: &str) -> [String; 6] {
    let (_, c0, h) = to_oklch(parse_hex(brand));
    let pages: Vec<Rgb> = ["dl_bg", "dl_surface"]
        .iter()
        .flat_map(|n| ground_both(n, true))
        .collect();
    let seen = |c: Rgb| pages.iter().all(|p| contrast(c, *p) >= 3.0);
    let up = |from: f64, chroma: f64, ok: &dyn Fn(Rgb) -> bool| {
        let mut l = from;
        loop {
            let c = from_oklch(l, chroma, h);
            if ok(c) || l >= 0.97 {
                return c;
            }
            l += 0.01;
        }
    };
    let on_button = from_oklch(0.21, (c0 * 0.25).min(0.03), h);
    let button = up(0.70, (c0 * 0.68).min(0.13), &|c| {
        seen(c) && contrast(c, on_button) >= 4.5
    });
    let fill = up(0.62, (c0 * 0.66).min(0.12), &seen);
    let container = from_oklch(0.30, (c0 * 0.35).min(0.055), h);
    let grounds = all_grounds(true, container);
    let ok = |c: Rgb| grounds.iter().all(|b| contrast(c, *b) >= 4.5);
    let text = up(0.80, (c0 * 0.55).min(0.10), &ok);
    let on_container = up(0.89, (c0 * 0.25).min(0.04), &ok);
    [
        to_hex(button),
        to_hex(on_button),
        to_hex(text),
        to_hex(fill),
        to_hex(container),
        to_hex(on_container),
    ]
}

/// The six tokens of [`NAMES`] for a swatch's brand colour, as `#rrggbb`,
/// in light or dark.
pub(crate) fn derive(brand: &str, dark: bool) -> [String; 6] {
    // The default accent is the palette's own set, exactly (dark: the pale
    // blue button with dark text, `#A9B4FF` on `#0F1659`), not a derivation.
    if brand.eq_ignore_ascii_case(DEFAULT_BRAND) {
        return NAMES.map(|name| {
            let (_, light, night) = *super::tokens::TOKENS
                .iter()
                .find(|(n, _, _)| *n == name)
                .unwrap_or_else(|| panic!("no token {name}"));
            to_hex(parse_hex(if dark { night } else { light }))
        });
    }
    if dark {
        return derive_dark(brand);
    }
    let base = parse_hex(brand);
    let g = |name: &str| ground(name, dark);
    let pages: Vec<Rgb> = ["dl_bg", "dl_surface"]
        .iter()
        .flat_map(|n| ground_both(n, dark))
        .collect();
    // The button: the text on it 4.5:1 and the shape 3:1 on the page; of
    // white and near-black text, the one that needs the smaller shift.
    let seen = |c: Rgb| pages.iter().all(|p| contrast(c, *p) >= 3.0);
    let with_white = nearest(base, dark, |c| seen(c) && contrast(c, WHITE) >= 4.5);
    let with_dark = nearest(base, dark, |c| seen(c) && contrast(c, DARK_TEXT) >= 4.5);
    let shift = |c: Rgb| (0..3).map(|i| (c[i] - base[i]).abs()).sum::<f64>();
    let (button, on_button) = // White is the palette's text on an accent: kept unless it would pull
    // the swatch well away from its colour (amber, yellow).
    if shift(with_white) <= shift(with_dark) + 0.3 {
        (with_white, WHITE)
    } else {
        (with_dark, DARK_TEXT)
    };
    let fill = nearest(base, dark, seen);
    // The tint behind chips and selected rows, and the text on it and on
    // every ground.
    let container = parse_hex(&to_hex(mix(
        g("dl_surface"),
        base,
        if dark { 0.22 } else { 0.14 },
    )));
    let grounds = all_grounds(dark, container);
    let text = nearest(base, dark, |c| {
        grounds.iter().all(|b| contrast(c, *b) >= 4.5)
    });
    [
        to_hex(button),
        to_hex(on_button),
        to_hex(text),
        to_hex(fill),
        to_hex(container),
        to_hex(text),
    ]
}

/// The Home hero tile's colours: the gradient, its shadow, the drawn phone and
/// its screen. They follow the accent ([`hero`]), so a custom colour tints them.
pub(crate) const HERO: [&str; 6] = [
    "dl_hero_1",
    "dl_hero_2",
    "dl_hero_shadow",
    "dl_hero_ink",
    "dl_hero_screen_1",
    "dl_hero_screen_2",
];

/// The [`HERO`] tokens for an accent whose light `dl_accent` is `brand`.
/// Ultramarine is the palette's own literals; any other keeps each literal's
/// relation to Ultramarine (lightness offset, share of the chroma, hue
/// offset) so the tile looks the same in another colour. The two gradient
/// ends stay dark enough for the tile's white text.
pub(crate) fn hero(brand: &str, dark: bool) -> [String; 6] {
    let literal = |name: &str| {
        let (_, light, night) = *super::tokens::TOKENS
            .iter()
            .find(|(n, _, _)| *n == name)
            .unwrap_or_else(|| panic!("no token {name}"));
        if dark {
            night
        } else {
            light
        }
    };
    if brand.eq_ignore_ascii_case(DEFAULT_BRAND) {
        return HERO.map(|name| literal(name).to_string());
    }
    let rgb = parse_hex(brand);
    let (lb, cb, hb) = to_oklch(rgb);
    let (l0, c0, h0) = to_oklch(parse_hex(DEFAULT_BRAND));
    HERO.map(|name| {
        let value = literal(name);
        if name == "dl_hero_shadow" {
            let alpha = value
                .rsplit(',')
                .next()
                .unwrap_or("0.3")
                .trim_end_matches(')');
            let [r, g, b] = rgb.map(|c| (c * 255.0).round() as u8);
            return format!("rgba({r},{g},{b},{alpha})");
        }
        let (l, c, h) = to_oklch(parse_hex(value));
        let mut level = (lb + l - l0).clamp(0.05, 0.97);
        let make = |level: f64| from_oklch(level, cb * c / c0, hb + h - h0);
        if matches!(name, "dl_hero_1" | "dl_hero_2") {
            while level > 0.05 && contrast(make(level), WHITE) < 4.0 {
                level -= 0.01;
            }
        }
        to_hex(make(level))
    })
}

/// [`hero`] for the accent tokens `set` (light and dark), cached: leaked once
/// per colour and style, like the custom tokens.
pub(crate) fn hero_tokens(light_brand: &str, dark: bool) -> &'static [String; 6] {
    static CACHE: Mutex<Vec<(String, bool, &'static [String; 6])>> = Mutex::new(Vec::new());
    let mut cache = CACHE.lock().unwrap();
    if let Some((_, _, set)) = cache
        .iter()
        .find(|(h, d, _)| h == light_brand && *d == dark)
    {
        return set;
    }
    let set: &'static [String; 6] = Box::leak(Box::new(hero(light_brand, dark)));
    cache.push((light_brand.to_string(), dark, set));
    set
}

/// The tokens of swatch `id` in a style; `None` for "system" or an unknown id.
pub(crate) fn tokens(id: &str, dark: bool) -> Option<&'static [String; 6]> {
    if id == CUSTOM {
        return custom_tokens(dark);
    }
    // One slot per swatch and style, filled on first use.
    static CACHE: [[OnceLock<[String; 6]>; 2]; SWATCHES.len()] =
        [const { [const { OnceLock::new() }; 2] }; SWATCHES.len()];
    let at = SWATCHES
        .iter()
        .position(|s| s.id == id && !s.hex.is_empty())?;
    Some(CACHE[at][usize::from(dark)].get_or_init(|| derive(SWATCHES[at].hex, dark)))
}

/// The id of the person's own colour (not a swatch: no entry in [`SWATCHES`],
/// which the phone mirrors).
pub(crate) const CUSTOM: &str = "custom";

static CUSTOM_HEX: Mutex<String> = Mutex::new(String::new());

/// `#rrggbb` (lower case) from `#rrggbb` or `rrggbb`; `None` for anything else.
pub(crate) fn sanitize_hex(text: &str) -> Option<String> {
    let t = text.trim();
    let digits = t.strip_prefix('#').unwrap_or(t);
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("#{}", digits.to_ascii_lowercase()))
}

/// The custom colour in force, if one was picked.
pub(crate) fn custom_hex() -> Option<String> {
    let hex = CUSTOM_HEX.lock().unwrap().clone();
    (!hex.is_empty()).then_some(hex)
}

/// Sets the custom colour (false and unchanged when `hex` is not a colour).
pub(crate) fn set_custom(hex: &str) -> bool {
    let Some(hex) = sanitize_hex(hex) else {
        return false;
    };
    *CUSTOM_HEX.lock().unwrap() = hex;
    true
}

/// The six tokens for a colour the person picked: exactly that colour, never
/// softened. Only legibility is added around it: the text on it is black or
/// white (whichever reads better), the accent text and the label on the tint
/// are the pick when it reads 4.5:1 on every ground (else shifted as little as
/// it takes: text, not the accent), the tint is a share of the pick.
pub(crate) fn derive_custom(hex: &str, dark: bool) -> [String; 6] {
    let base = parse_hex(hex);
    let g = |name: &str| ground(name, dark);
    let on = if contrast(base, WHITE) >= contrast(base, BLACK) {
        WHITE
    } else {
        BLACK
    };
    let container = parse_hex(&to_hex(mix(
        g("dl_surface"),
        base,
        if dark { 0.22 } else { 0.14 },
    )));
    let grounds = all_grounds(dark, container);
    let text = nearest(base, dark, |c| {
        grounds.iter().all(|b| contrast(c, *b) >= 4.5)
    });
    [
        to_hex(base),
        to_hex(on),
        to_hex(text),
        to_hex(base),
        to_hex(container),
        to_hex(text),
    ]
}

fn custom_tokens(dark: bool) -> Option<&'static [String; 6]> {
    // Leaked on purpose, once per colour and style: a person picks a few.
    static CACHE: Mutex<Vec<(String, bool, &'static [String; 6])>> = Mutex::new(Vec::new());
    let hex = custom_hex()?;
    let mut cache = CACHE.lock().unwrap();
    if let Some((_, _, set)) = cache.iter().find(|(h, d, _)| *h == hex && *d == dark) {
        return Some(set);
    }
    let set: &'static [String; 6] = Box::leak(Box::new(derive_custom(&hex, dark)));
    cache.push((hex, dark, set));
    Some(set)
}

static CHOICE: Mutex<String> = Mutex::new(String::new());

/// The swatch in force ("system" when none was chosen).
pub(crate) fn choice() -> String {
    let id = CHOICE.lock().unwrap().clone();
    if id.is_empty() {
        "system".into()
    } else {
        id
    }
}

/// Puts a choice in force (an unknown id is "system"). Call
/// `application::reload_styles` afterwards to repaint.
pub(crate) fn set_choice(id: &str) {
    let known = SWATCHES.iter().any(|s| s.id == id) || (id == CUSTOM && custom_hex().is_some());
    *CHOICE.lock().unwrap() = if known {
        id.to_string()
    } else {
        "system".into()
    };
}

fn path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("appearance-accent")
}

/// The stored choice in `dir` (DeskLink's config directory); "system" when
/// there is none or it is not a swatch.
pub(crate) fn load_from(dir: &std::path::Path) -> String {
    let text = std::fs::read_to_string(path(dir)).unwrap_or_default();
    let id = text.trim();
    if SWATCHES.iter().any(|s| s.id == id) || (id == CUSTOM && load_custom_from(dir).is_some()) {
        id.to_string()
    } else {
        "system".into()
    }
}

fn custom_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("appearance-accent-custom")
}

/// The stored custom colour in `dir`, validated (`#rrggbb`).
pub(crate) fn load_custom_from(dir: &std::path::Path) -> Option<String> {
    sanitize_hex(&std::fs::read_to_string(custom_path(dir)).ok()?)
}

pub(crate) fn save_custom_to(dir: &std::path::Path, hex: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(custom_path(dir), hex)
}

pub(crate) fn save_custom(hex: &str) {
    if let Some(dir) = config_dir() {
        if let Err(error) = save_custom_to(&dir, hex) {
            eprintln!("[UI] Could not save the custom colour: {error}");
        }
    }
}

pub(crate) fn save_to(dir: &std::path::Path, id: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(path(dir), id)
}

fn config_dir() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("desklink"))
}

fn match_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("appearance-match-system")
}

/// Whether "Match the system look" is stored in `dir` (off when absent).
pub(crate) fn load_match_from(dir: &std::path::Path) -> bool {
    std::fs::read_to_string(match_path(dir)).is_ok_and(|text| text.trim() == "on")
}

pub(crate) fn save_match_to(dir: &std::path::Path, on: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(match_path(dir), if on { "on" } else { "off" })
}

fn theme_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("appearance-theme")
}

/// The stored theme in `dir`. Migration, when none is stored: "match the
/// system look" on is the System look; a person who had changed an
/// appearance setting (style, accent) keeps the earlier look, Classic;
/// everyone else (a fresh config) gets Neutral.
pub(crate) fn load_theme_from(dir: &std::path::Path) -> super::tokens::Theme {
    use super::tokens::Theme;
    if let Some(theme) = std::fs::read_to_string(theme_path(dir))
        .ok()
        .and_then(|text| Theme::from_id(&text))
    {
        return theme;
    }
    if load_match_from(dir) {
        Theme::System
    } else if [
        "appearance",
        "appearance-accent",
        "appearance-accent-custom",
    ]
    .iter()
    .any(|name| dir.join(name).exists())
    {
        Theme::Classic
    } else {
        Theme::Neutral
    }
}

pub(crate) fn save_theme_to(
    dir: &std::path::Path,
    theme: super::tokens::Theme,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(theme_path(dir), theme.id())
}

/// The theme in force at start; a migrated choice is stored, so a later
/// change of style or accent cannot turn it into another one.
pub(crate) fn load_theme() -> super::tokens::Theme {
    let Some(dir) = config_dir() else {
        return super::tokens::Theme::Neutral;
    };
    let theme = load_theme_from(&dir);
    if !theme_path(&dir).exists() {
        let _ = save_theme_to(&dir, theme);
    }
    theme
}

pub(crate) fn save_theme(theme: super::tokens::Theme) {
    if let Some(dir) = config_dir() {
        if let Err(error) = save_theme_to(&dir, theme) {
            eprintln!("[UI] Could not save the theme: {error}");
        }
    }
}

/// A small look choice of Appearance ("Serif titles"): a file in DeskLink's
/// config directory.
pub(crate) fn load_flag(name: &str, default: bool) -> bool {
    config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(format!("appearance-{name}"))).ok())
        .map_or(default, |text| text.trim() == "on")
}

pub(crate) fn save_flag(name: &str, on: bool) {
    if let Some(dir) = config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            dir.join(format!("appearance-{name}")),
            if on { "on" } else { "off" },
        );
    }
}

pub(crate) fn load_match() -> bool {
    config_dir().is_some_and(|dir| load_match_from(&dir))
}

pub(crate) fn save_match(on: bool) {
    if let Some(dir) = config_dir() {
        if let Err(error) = save_match_to(&dir, on) {
            eprintln!("[UI] Could not save the system look: {error}");
        }
    }
}

pub(crate) fn load() -> String {
    if let Some(hex) = config_dir().and_then(|dir| load_custom_from(&dir)) {
        set_custom(&hex);
    }
    config_dir().map_or_else(|| "system".into(), |dir| load_from(&dir))
}

pub(crate) fn save(id: &str) {
    if let Some(dir) = config_dir() {
        if let Err(error) = save_to(&dir, id) {
            eprintln!("[UI] Could not save the accent colour: {error}");
        }
    }
}

/// Where the Appearance choice is kept: `~/.config/desklink/appearance`.
fn appearance_path() -> Option<std::path::PathBuf> {
    Some(config_dir()?.join("appearance"))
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

/// Compact density (Settings > Appearance): tighter rows. A local preference,
/// `appearance-density` beside the theme.
pub(crate) fn load_compact() -> bool {
    config_dir().is_some_and(|dir| {
        std::fs::read_to_string(dir.join("appearance-density")).is_ok_and(|t| t.trim() == "compact")
    })
}

pub(crate) fn save_compact(on: bool) {
    if let Some(dir) = config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Err(error) = std::fs::write(
            dir.join("appearance-density"),
            if on { "compact" } else { "comfortable" },
        ) {
            eprintln!("[UI] Could not save the density: {error}");
        }
    }
}

/// The rules compact density adds: rows 8 px shorter, tiles and cards 8 px
/// tighter. (Hit targets stay at the 40 px minimum for buttons.)
pub(crate) const COMPACT_CSS: &str = ".navigation-sidebar > row { min-height: 32px; margin: 0; }\n\
    .dl-row, row.activatable { min-height: 40px; }\n\
    .dl-card, .dl-row-group { padding-top: 8px; padding-bottom: 8px; }\n";

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(name: &str, tokens: &[String; 6]) -> Rgb {
        parse_hex(&tokens[NAMES.iter().position(|n| *n == name).unwrap()])
    }

    /// The default accent is the canvas's own pair: in dark the pale blue
    /// button with dark text.
    #[test]
    fn the_default_accent_is_the_palettes_own_set() {
        let dark = derive("#3b47d1", true);
        assert_eq!(rgb("dl_accent", &dark), parse_hex("#a9b4ff"));
        assert_eq!(rgb("dl_on_accent", &dark), parse_hex("#0f1659"));
        let light = derive("#3b47d1", false);
        assert_eq!(rgb("dl_accent", &light), parse_hex("#3b47d1"));
        assert_eq!(rgb("dl_on_accent", &light), parse_hex("#ffffff"));
    }

    /// Every swatch, light and dark: text on the accent 4.5:1, the button
    /// and the fill 3:1 on the page and the cards, accent text 4.5:1 on
    /// every ground and on the tint, and the text on the tint too.
    #[test]
    fn every_swatch_keeps_its_contrast_in_light_and_dark() {
        for swatch in SWATCHES.iter().filter(|s| !s.hex.is_empty()) {
            for dark in [false, true] {
                let t = derive(swatch.hex, dark);
                let at =
                    |m: &str| format!("{} {}", swatch.id, if dark { "dark" } else { "light" }) + m;
                let g = |n: &str| ground(n, dark);
                let r = contrast(rgb("dl_on_accent", &t), rgb("dl_accent", &t));
                assert!(r >= 4.5, "{}: text on accent {r:.2}", at(""));
                for page in ["dl_bg", "dl_surface"] {
                    for token in ["dl_accent", "dl_accent_fill"] {
                        let r = contrast(rgb(token, &t), g(page));
                        assert!(r >= 3.0, "{}: {token} on {page} {r:.2}", at(""));
                    }
                }
                let container = rgb("dl_accent_container", &t);
                for token in ["dl_accent_text", "dl_on_accent_container"] {
                    for (name, bg) in [
                        ("dl_bg", g("dl_bg")),
                        ("dl_sidebar", g("dl_sidebar")),
                        ("dl_surface", g("dl_surface")),
                        ("dl_surface_2", g("dl_surface_2")),
                        ("container", container),
                    ] {
                        let r = contrast(rgb(token, &t), bg);
                        assert!(r >= 4.5, "{}: {token} on {name} {r:.2}", at(""));
                    }
                }
            }
        }
    }

    /// A swatch is still recognisably its colour: the shift is small for the
    /// strong ones and every swatch differs from the others.
    #[test]
    fn the_swatches_differ_and_stay_near_their_colour() {
        let mut seen = std::collections::HashSet::new();
        for swatch in SWATCHES.iter().filter(|s| !s.hex.is_empty()) {
            for dark in [false, true] {
                let button = derive(swatch.hex, dark)[0].clone();
                assert!(seen.insert((button.clone(), dark)), "{} repeats", swatch.id);
                let (a, b) = (parse_hex(swatch.hex), parse_hex(&button));
                let drift = (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f64>();
                assert!(drift < 1.2, "{} drifted {drift:.2} in {dark}", swatch.id);
            }
        }
        assert_eq!(SWATCHES[0].id, "system");
        assert_eq!(SWATCHES.len(), 11);
    }

    /// "System" and an unknown id replace nothing; a swatch replaces all six
    /// tokens and not the next one.
    #[test]
    fn system_replaces_nothing_and_a_swatch_the_six_tokens() {
        assert!(tokens("system", false).is_none() && tokens("plaid", true).is_none());
        for name in NAMES {
            assert!(super::super::tokens::TOKENS
                .iter()
                .any(|(n, _, _)| *n == name));
        }
        assert_eq!(tokens("red", true).unwrap()[0], derive("#e62d42", true)[0]);
    }

    /// A custom colour is used exactly as picked: the button and the fill are
    /// the hex in light and dark, the text on it is whichever of black and
    /// white reads better, the accent text reads on every ground.
    #[test]
    fn a_custom_colour_is_used_exactly_with_legible_text() {
        for hex in [
            "#ff0000", "#00ff00", "#0000ff", "#ffffff", "#000000", "#808080", "#ffff00", "#2190a4",
            "#ff1493", "#f5f5f5", "#101010", "#7f7f80",
        ] {
            for dark in [false, true] {
                let t = derive_custom(hex, dark);
                let (base, on) = (parse_hex(hex), rgb("dl_on_accent", &t));
                assert_eq!(t[0], hex, "{hex} button");
                assert_eq!(t[3], hex, "{hex} fill");
                let best = contrast(base, WHITE).max(contrast(base, BLACK));
                assert!((contrast(base, on) - best).abs() < 1e-9, "{hex} on-text");
                let text = rgb("dl_accent_text", &t);
                let container = rgb("dl_accent_container", &t);
                for name in ["dl_bg", "dl_sidebar", "dl_surface", "dl_surface_2"] {
                    let r = contrast(text, ground(name, dark));
                    assert!(r >= 4.5, "{hex} dark={dark} text on {name} {r:.2}");
                }
                assert!(contrast(text, container) >= 4.5, "{hex} text on tint");
            }
        }
    }

    #[test]
    fn custom_hex_is_validated_kept_and_resolved() {
        assert_eq!(sanitize_hex(" #FF00aa\n").as_deref(), Some("#ff00aa"));
        assert_eq!(sanitize_hex("ff00aa").as_deref(), Some("#ff00aa"));
        for bad in [
            "",
            "#fff",
            "#ff00a",
            "#ff00aaa",
            "#gg0000",
            "red",
            "#ff00aa;x",
        ] {
            assert!(sanitize_hex(bad).is_none(), "{bad}");
        }
        let dir = std::env::temp_dir().join(format!("desklink-custom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load_custom_from(&dir).is_none());
        save_to(&dir, CUSTOM).unwrap();
        assert_eq!(load_from(&dir), "system", "custom without a colour");
        save_custom_to(&dir, "#2190A4").unwrap();
        assert_eq!(load_custom_from(&dir).as_deref(), Some("#2190a4"));
        assert_eq!(load_from(&dir), CUSTOM);
        std::fs::write(custom_path(&dir), "nonsense").unwrap();
        assert!(load_custom_from(&dir).is_none());
        assert_eq!(load_from(&dir), "system");
        let _ = std::fs::remove_dir_all(&dir);
        // Token resolution: the choice reads the pick.
        assert!(set_custom("#ff1493") && !set_custom("pink"));
        let t = tokens(CUSTOM, true).unwrap();
        assert_eq!(t[0], "#ff1493");
        assert_eq!(tokens(CUSTOM, false).unwrap()[3], "#ff1493");
        assert_eq!(
            super::super::tokens::value_in(false, CUSTOM, "dl_accent_fill", true, false),
            Some("#ff1493")
        );
    }

    #[test]
    fn the_choice_is_kept_and_a_bad_file_means_system() {
        let dir = std::env::temp_dir().join(format!("desklink-accent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_from(&dir), "system", "nothing stored");
        for swatch in SWATCHES {
            save_to(&dir, swatch.id).unwrap();
            assert_eq!(load_from(&dir), swatch.id);
        }
        std::fs::write(path(&dir), "plaid\n").unwrap();
        assert_eq!(load_from(&dir), "system");
        std::fs::write(path(&dir), "purple\n").unwrap();
        assert_eq!(load_from(&dir), "purple", "a trailing newline is fine");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
