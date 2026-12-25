//! How DeskLink looks: the style, the theme and the accent a person chose, and the colours that follow from them. The
//! colours are the Linux app's own (`tokens`, `accent`); a window only fills them in.

use std::sync::Mutex;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::accent;
use crate::tokens::{self, Theme};

/// The accent the system is set to, once it is asked for.
fn follow_system() {
    static LAST: Mutex<Option<String>> = Mutex::new(None);
    let now = crate::os::desktop_env::accent();
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *last != now {
        tokens::set_system_accent(now.clone());
        *last = now;
    }
}

/// The saved choices, put in force once.
fn load() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        accent::set_choice(&accent::load());
        tokens::set_theme(accent::load_theme());
    });
}

/// "system" is what the accent was before there was a choice: it is Ultramarine.
fn chosen() -> String {
    match accent::choice().as_str() {
        "system" => "ultramarine".into(),
        choice => choice.into(),
    }
}

type Rgba = [f64; 4];

/// A token's value as it is written: `#rrggbb`, `rgba(…)`, or one of these mixed with the accent.
fn colour(theme: Theme, name: &str, dark: bool) -> Rgba {
    let choice = accent::choice();
    let value = tokens::value_th(theme, &choice, name, dark, false).unwrap_or("transparent");
    read(value, || colour(theme, "dl_accent", dark))
}

fn read(value: &str, accent: impl Fn() -> Rgba) -> Rgba {
    let hex = |text: &str| {
        let [r, g, b] = accent::parse_hex(text);
        [r, g, b, 1.0]
    };
    let inside = |head: &str| -> Option<Vec<&str>> {
        let rest = value.strip_prefix(head)?.strip_suffix(')')?;
        Some(rest.split(',').map(str::trim).collect())
    };
    let number = |text: &str| text.parse::<f64>().unwrap_or(0.0);
    if value.starts_with('#') {
        return hex(value);
    }
    if let Some([r, g, b, a]) = inside("rgba(").as_deref() {
        return [
            number(r) / 255.0,
            number(g) / 255.0,
            number(b) / 255.0,
            number(a),
        ];
    }
    if let Some([_, a]) = inside("alpha(").as_deref() {
        let [r, g, b, _] = accent();
        return [r, g, b, number(a)];
    }
    if let Some([ground, _, share]) = inside("mix(").as_deref() {
        return mixed(hex(ground), accent(), number(share));
    }
    [0.0; 4]
}

fn mixed(a: Rgba, b: Rgba, share: f64) -> Rgba {
    std::array::from_fn(|at| a[at] * (1.0 - share) + b[at] * share)
}

/// `#AARRGGBB`, as XAML writes it.
fn written([r, g, b, a]: Rgba) -> String {
    let alpha = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{alpha:02X}{}",
        accent::to_hex([r, g, b])[1..].to_uppercase()
    )
}

/// The window's brushes that are not as they are drawn: none for the look DeskLink comes with.
fn brushes(dark: bool) -> Map<String, Value> {
    let theme = tokens::theme();
    let own_accent = theme == Theme::System || chosen() != "ultramarine";
    let get = |name: &str| colour(theme, name, dark);
    let mut out = Map::new();
    let mut set = |name: &str, value: Rgba| {
        out.insert(name.into(), json!(written(value)));
    };
    let faint = |[r, g, b, _]: Rgba, alpha: f64| [r, g, b, alpha];
    if own_accent {
        let accent = get("dl_accent");
        set("Accent", accent);
        set("OnAccent", get("dl_on_accent"));
        set("DlAccentBrush", get("dl_accent_text"));
        set("DlAccentSoftBrush", get("dl_accent_container"));
        set(
            "DlAccentLineBrush",
            faint(accent, if dark { 0.30 } else { 0.25 }),
        );
        set("DlOnAccentSoftBrush", get("dl_on_accent_container"));
        set("DlFoundBrush", get("dl_accent_fill"));
        set("Hero1", get("dl_hero_1"));
        set("Hero2", get("dl_hero_2"));
    }
    if theme != Theme::Neutral {
        let (card, raised, text) = (get("dl_surface"), get("dl_surface_2"), get("dl_text"));
        // The cards of Tinted take a breath of the accent, as on Linux.
        let (tint, more) = if theme == Theme::Classic {
            (0.03, 0.045)
        } else {
            (0.0, 0.0)
        };
        let layer = faint(get("dl_panel"), if dark { 0.85 } else { 0.90 });
        set("DlGroundBrush", get("dl_window_tint"));
        set("DlLayerBrush", layer);
        set("NavigationViewContentBackground", layer);
        set("DlCardBrush", mixed(card, get("dl_accent"), tint));
        set("DlCardLineBrush", get("dl_hairline"));
        set("DlRaisedBrush", mixed(raised, get("dl_accent"), more));
        set("DlRaisedOverBrush", mixed(raised, text, 0.06));
        set("DlTextBrush", text);
        set("DlDimBrush", get("dl_text_dim"));
        set("DlHintBrush", get("dl_hint"));
        for (brush, name) in [("Good", "success"), ("Warn", "warn"), ("Bad", "error")] {
            set(&format!("Dl{brush}Brush"), get(&format!("dl_{name}_text")));
            set(
                &format!("Dl{brush}SoftBrush"),
                get(&format!("dl_{name}_container")),
            );
        }
    }
    out
}

/// What a small picture of the window needs, in one theme and style.
fn picture(theme: Theme, dark: bool) -> Value {
    let get = |name: &str| written(colour(theme, name, dark));
    json!({
        "ground": get("dl_window_tint"),
        "side": get("dl_sidebar"),
        "page": get(if theme == Theme::System { "dl_surface" } else { "dl_panel" }),
        "text": get("dl_text"),
        "dim": get("dl_text_dim"),
        "accent": get("dl_accent"),
    })
}

/// The choices, what there is to choose from, and the colours in force.
pub(crate) fn now() -> Value {
    load();
    follow_system();
    let chosen = chosen();
    let swatch = |id: &str, name: &str| {
        let shown = |dark: bool| accent::tokens(id, dark).map(|set| set[3].clone());
        json!({ "id": id, "name": name, "on": id == chosen, "light": shown(false), "dark": shown(true) })
    };
    let mut swatches: Vec<Value> = accent::SWATCHES
        .iter()
        .filter(|swatch| swatch.id != "system")
        .map(|one| swatch(one.id, one.name))
        .collect();
    swatches.push(swatch(accent::CUSTOM, "Custom colour"));
    json!({
        "style": accent::load_appearance(),
        "serif": accent::load_flag("serif", true),
        "compact": accent::load_compact(),
        "custom": accent::custom_hex(),
        // The system look has the system's accent, so there is none to choose.
        "own_accent": tokens::theme() != Theme::System,
        "themes": Theme::ALL.map(|theme| json!({
            "id": theme.id(),
            "name": theme.name(),
            "on": theme == tokens::theme(),
            "light": picture(theme, false),
            "dark": picture(theme, true),
        })),
        "swatches": swatches,
        "light": brushes(false),
        "dark": brushes(true),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Change {
    /// "system", "light" or "dark".
    Style(String),
    Theme(String),
    /// A swatch, or a colour of the person's own (`#rrggbb`).
    Accent(String),
    Serif(bool),
    Compact(bool),
}

/// The two switches of the look, for the settings' list.
pub(crate) fn is_on(key: &str) -> bool {
    match key {
        "serif" => accent::load_flag("serif", true),
        _ => accent::load_compact(),
    }
}

pub(crate) fn change(what: Change) -> Result<Value, String> {
    load();
    match what {
        Change::Style(style) => accent::save_appearance(&style),
        Change::Theme(id) => {
            let theme = Theme::from_id(&id).ok_or("There is no such theme")?;
            tokens::set_theme(theme);
            accent::save_theme(theme);
        }
        Change::Accent(id) => {
            let id = if id.starts_with('#') {
                if !accent::set_custom(&id) {
                    return Err("That is not a colour".into());
                }
                accent::save_custom(&id);
                accent::CUSTOM
            } else {
                &id
            };
            accent::set_choice(id);
            accent::save(id);
        }
        Change::Serif(on) => accent::save_flag("serif", on),
        Change::Compact(on) => accent::save_compact(on),
    }
    Ok(now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tokens_every_form_is_a_colour() {
        let blue = || [0.0, 0.0, 1.0, 1.0];
        assert_eq!(written(read("#ff8000", blue)), "#FFFF8000");
        assert_eq!(written(read("rgba(0,0,0,0.5)", blue)), "#80000000");
        assert_eq!(written(read("alpha(@dl_accent, 0.2)", blue)), "#330000FF");
        assert_eq!(
            written(read("mix(#ffffff, @dl_accent, 0.5)", blue)),
            "#FF8080FF"
        );
        assert_eq!(written(read("transparent", blue)), "#00000000");
    }

    /// Every token a window's brush is made from is there and is read, in each theme.
    #[test]
    fn the_look_it_comes_with_changes_nothing_and_every_other_one_is_whole() {
        for theme in Theme::ALL {
            tokens::set_theme(theme);
            for dark in [false, true] {
                let brushes = brushes(dark);
                assert_eq!(brushes.is_empty(), theme == Theme::Neutral, "{theme:?}");
                for (name, value) in brushes {
                    assert_ne!(value, "#00000000", "{theme:?} {name}");
                }
            }
        }
    }
}
