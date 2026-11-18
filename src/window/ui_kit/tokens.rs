//! The shared design tokens (`docs/UI-REDESIGN.md` 2.1), value for value the
//! phone's `DeskLinkColors`. This is the one place that defines the colours:
//! light, dark and high contrast. Every value is a `dl_*` token; the names the
//! stylesheets and libadwaita read (`window_bg_color`, `text_dim`, `mint`...)
//! are aliases of them ([`ADW_ALIASES`], [`LEGACY_ALIASES`]), emitted by
//! [`css`] / [`accent_css`] with the aliased token's value.
//!
//! Emitted by [`css`] as `@define-color dl_x` (libadwaita 1.5) and, from 1.6,
//! `--dl-x` on `:root`, next to the palette and swapped with it when the
//! style changes (light, dark, high contrast).

/// (name, light, dark). The phone's field is in the comment.
pub(crate) const TOKENS: &[(&str, &str, &str)] = &[
    // bg, sidebar, surface (cards), surface2 (tonal fill, key caps, icon squares).
    ("dl_bg", "#f7f7f4", "#131315"),
    ("dl_sidebar", "#efefeb", "#17171a"),
    ("dl_surface", "#ffffff", "#1b1b1e"),
    ("dl_surface_2", "#ecece8", "#252529"),
    // hairline: decorative only. outline: fields, unchecked switch (3:1).
    ("dl_hairline", "rgba(0,0,0,0.07)", "rgba(255,255,255,0.07)"),
    ("dl_outline", "#8a8a92", "#6a6a74"),
    // text, textDim, hint; textFaint is for glyphs only, never text.
    ("dl_text", "#18181b", "#f2f2f3"),
    ("dl_text_dim", "#585860", "#a8a8b2"),
    ("dl_hint", "#6a6a72", "#9494a0"),
    ("dl_text_faint", "#8f8f97", "#71717a"),
    // inverse / onInverse: the toast.
    ("dl_inverse", "#2f3036", "#e6e6ea"),
    ("dl_on_inverse", "#f1f1f3", "#18181b"),
    // accent = actions and selection.
    ("dl_accent", "#2f52d0", "#a9b8ff"),
    ("dl_on_accent", "#ffffff", "#10183f"),
    ("dl_accent_text", "#2a4cc4", "#a9b8ff"),
    ("dl_accent_container", "#e2e8fb", "#262d52"),
    ("dl_on_accent_container", "#1b2f7a", "#dfe5ff"),
    // success (mint) = connected, done.
    ("dl_success", "#0f9b72", "#3fd1a2"),
    ("dl_success_text", "#0b7a59", "#3fd1a2"),
    ("dl_success_container", "#e1f4ec", "#14302a"),
    ("dl_on_success_container", "#0b7a59", "#3fd1a2"),
    // warn (amber) = waiting on you.
    ("dl_warn", "#c98a00", "#ffc24d"),
    ("dl_warn_text", "#8a5a00", "#f5b84a"),
    ("dl_warn_container", "#fbf1dc", "#33290f"),
    ("dl_on_warn_container", "#8a5a00", "#f5b84a"),
    // error (red) = failed, stop, unpair. on_error: text on the solid fill.
    ("dl_error", "#b42626", "#ff6b6b"),
    ("dl_on_error", "#ffffff", "#18181b"),
    ("dl_error_text", "#b42626", "#ff8a8a"),
    ("dl_error_container", "#fbe9e8", "#3a1d1f"),
    ("dl_on_error_container", "#b42626", "#ff8a8a"),
    // live (coral) = the other device is using this one. Always with an End.
    ("dl_live", "#e5533d", "#ff7c66"),
    ("dl_live_text", "#b03a25", "#ff9a88"),
    ("dl_live_container", "#fbebe7", "#34201c"),
    ("dl_on_live_container", "#b03a25", "#ff9a88"),
    // The edge of cards, tiles and fields: the hairline, a solid line in
    // high contrast (see HIGH_CONTRAST below).
    ("dl_edge", "rgba(0,0,0,0.07)", "rgba(255,255,255,0.07)"),
    // Values the aliases below need that no kit token has (the look of the
    // windows not redesigned yet is kept value for value).
    ("dl_sidebar_2", "#f3f3f0", "#151518"),
    ("dl_on_fill", "#ffffff", "#0d0e10"),
    ("dl_accent_fill", "#3b63e6", "#7c95ff"),
    ("dl_accent_ink", "#2f55d4", "#98abff"),
    ("dl_danger", "#c93030", "#ff6b6b"),
    (
        "dl_danger_soft",
        "rgba(211,58,58,0.09)",
        "rgba(255,107,107,0.12)",
    ),
    ("dl_warn_ink", "#9a6a00", "#ffc24d"),
    (
        "dl_fill_soft",
        "rgba(0,0,0,0.055)",
        "rgba(255,255,255,0.08)",
    ),
    ("dl_rule", "rgba(0,0,0,0.07)", "rgba(255,255,255,0.07)"),
    (
        "dl_hairline_strong",
        "rgba(0,0,0,0.14)",
        "rgba(255,255,255,0.16)",
    ),
    ("dl_text_muted", "#6b6b73", "#a1a1aa"),
    ("dl_text_subtle", "#6c6c74", "#8c8c95"),
    (
        "dl_live_edge",
        "rgba(229,83,61,0.25)",
        "rgba(255,124,102,0.3)",
    ),
    ("dl_avatar_bg", "#e8ecf9", "#28305a"),
    ("dl_avatar_fg", "#2f55d4", "#dfe5ff"),
    ("dl_card_edge", "rgba(0,0,0,0.06)", "rgba(255,255,255,0.06)"),
    ("dl_card_shadow", "rgba(0,0,0,0.04)", "transparent"),
    // The terminal stays dark in both styles: it is the hero object.
    ("dl_terminal_bg", "#0e0f11", "#0e0f11"),
    ("dl_terminal_fg", "#d9dbe0", "#d9dbe0"),
    ("dl_terminal_lines", "#8b9099", "#8b9099"),
    ("dl_terminal_dim", "#7c818b", "#7c818b"),
    ("dl_terminal_prompt", "#86d3a8", "#86d3a8"),
    ("dl_terminal_coral", "#ff9a88", "#ff9a88"),
    // The Files viewer's stage: dark in both styles, like the terminal.
    ("dl_stage", "#111214", "#111214"),
    ("dl_on_stage", "#f2f2f3", "#f2f2f3"),
    ("dl_on_stage_dim", "#b4b4bd", "#b4b4bd"),
    ("dl_stage_raised", "#1d1e22", "#1d1e22"),
    ("dl_stage_ring", "#a9b8ff", "#a9b8ff"),
];

/// libadwaita's named colours (and its 1.6 `--x-y-color` variables), as
/// aliases of tokens. They are not set in high contrast, which keeps
/// libadwaita's own. The accent ones are loaded apart ([`accent_css`]).
pub(crate) const ADW_ALIASES: &[(&str, &str)] = &[
    ("window_bg_color", "dl_bg"),
    ("window_fg_color", "dl_text"),
    ("view_bg_color", "dl_surface"),
    ("view_fg_color", "dl_text"),
    ("card_bg_color", "dl_surface"),
    ("card_fg_color", "dl_text"),
    ("headerbar_bg_color", "dl_bg"),
    ("headerbar_fg_color", "dl_text"),
    ("headerbar_backdrop_color", "dl_bg"),
    ("sidebar_bg_color", "dl_sidebar"),
    ("sidebar_fg_color", "dl_text"),
    ("sidebar_backdrop_color", "dl_sidebar"),
    // An inner split view's list (Notes): between the sidebar and the window.
    ("secondary_sidebar_bg_color", "dl_sidebar_2"),
    ("secondary_sidebar_fg_color", "dl_text"),
    ("secondary_sidebar_backdrop_color", "dl_sidebar_2"),
    ("popover_bg_color", "dl_surface"),
    ("popover_fg_color", "dl_text"),
    ("dialog_bg_color", "dl_surface"),
    ("dialog_fg_color", "dl_text"),
    ("accent_bg_color", "dl_accent_fill"),
    ("accent_fg_color", "dl_on_fill"),
    ("accent_color", "dl_accent_ink"),
    ("success_bg_color", "dl_success"),
    ("success_fg_color", "dl_on_fill"),
    // One step off the old #0b7a5a in light: the kit's own success text.
    ("success_color", "dl_success_text"),
    ("warning_bg_color", "dl_warn"),
    ("warning_fg_color", "dl_on_fill"),
    ("warning_color", "dl_warn_ink"),
    ("error_bg_color", "dl_danger"),
    ("error_fg_color", "dl_on_fill"),
    ("error_color", "dl_danger"),
    ("destructive_bg_color", "dl_danger"),
    ("destructive_fg_color", "dl_on_fill"),
    ("destructive_color", "dl_danger"),
];

/// The names `style.css`, `files-ui.css` and `wave-c.css` read (the design's
/// `k`, `l`, `t2`, `m`, `o`... names), as aliases of tokens.
pub(crate) const LEGACY_ALIASES: &[(&str, &str)] = &[
    ("surface_2", "dl_fill_soft"),
    ("hairline", "dl_rule"),
    ("hairline_strong", "dl_hairline_strong"),
    ("text_dim", "dl_text_muted"),
    ("text_faint", "dl_text_subtle"),
    ("mint", "dl_success"),
    ("coral", "dl_live"),
    ("coral_text", "dl_live_text"),
    ("coral_bg", "dl_live_container"),
    ("coral_border", "dl_live_edge"),
    ("amber", "dl_warn_ink"),
    ("avatar_bg", "dl_avatar_bg"),
    ("avatar_fg", "dl_avatar_fg"),
    ("danger", "dl_danger"),
    ("danger_bg", "dl_danger_soft"),
    ("card_edge", "dl_card_edge"),
    ("card_shadow_near", "dl_card_shadow"),
    ("terminal_bg", "dl_terminal_bg"),
    ("terminal_fg", "dl_terminal_fg"),
    ("terminal_lines", "dl_terminal_lines"),
    ("terminal_dim", "dl_terminal_dim"),
    ("terminal_prompt", "dl_terminal_prompt"),
    ("terminal_coral", "dl_terminal_coral"),
];

/// High contrast (`UI-REDESIGN.md` 2.1): (name, light, dark) replacing the
/// value above. Text goes to black/white and the semantic text colours to
/// at least 8:1; edges become solid.
pub(crate) const HIGH_CONTRAST: &[(&str, &str, &str)] = &[
    ("dl_text", "#000000", "#ffffff"),
    ("dl_text_dim", "#3a3a40", "#d0d0d8"),
    ("dl_hint", "#3a3a40", "#d0d0d8"),
    ("dl_outline", "#000000", "#ffffff"),
    ("dl_hairline", "#3a3a40", "#d0d0d8"),
    ("dl_edge", "#000000", "#ffffff"),
    ("dl_accent_text", "#1a2f9e", "#c4ceff"),
    ("dl_on_accent_container", "#1a2f9e", "#c4ceff"),
    ("dl_success_text", "#005a3f", "#6fe8bd"),
    ("dl_on_success_container", "#005a3f", "#6fe8bd"),
    ("dl_warn_text", "#6b4300", "#ffd27a"),
    ("dl_on_warn_container", "#6b4300", "#ffd27a"),
    ("dl_error_text", "#8f1111", "#ffa3a3"),
    ("dl_on_error_container", "#8f1111", "#ffa3a3"),
    ("dl_live_text", "#8a2a18", "#ffb5a8"),
    ("dl_on_live_container", "#8a2a18", "#ffb5a8"),
    // The older names' strokes and dim text follow the text colour.
    (
        "dl_rule",
        "alpha(currentColor, 0.6)",
        "alpha(currentColor, 0.6)",
    ),
    (
        "dl_hairline_strong",
        "alpha(currentColor, 0.6)",
        "alpha(currentColor, 0.6)",
    ),
    (
        "dl_card_edge",
        "alpha(currentColor, 0.6)",
        "alpha(currentColor, 0.6)",
    ),
    (
        "dl_text_muted",
        "alpha(currentColor, 0.85)",
        "alpha(currentColor, 0.85)",
    ),
    (
        "dl_text_subtle",
        "alpha(currentColor, 0.85)",
        "alpha(currentColor, 0.85)",
    ),
    ("dl_card_shadow", "transparent", "transparent"),
];

/// Extra rules in high contrast only (GTK CSS has no contrast media query
/// on libadwaita 1.5): every card, tile, field and chip gets a solid 1.5 px
/// edge, and tonal fills become outlines.
pub(crate) const HIGH_CONTRAST_RULES: &str = "\
.dl-card, .dl-tile, .dl-quick, .dl-band, .dl-chip-face, .dl-segmented, .dl-pill, .dl-btn-outline, .dl-btn-tonal, .dl-row-group {\
 box-shadow: 0 0 0 1.5px @dl_edge; }\n\
.dl-tile, .dl-quick, .dl-chip-face, .dl-btn-tonal, .dl-pill { background-image: none; background-color: transparent; }\n\
.dl-tile.primary { background-color: @dl_accent; }\n";

/// The value of `name` in a style, high contrast included.
pub(crate) fn value(name: &str, dark: bool, contrast: bool) -> Option<&'static str> {
    let pick = |&(_, light, dark_value): &(&str, &'static str, &'static str)| {
        if dark {
            dark_value
        } else {
            light
        }
    };
    if contrast {
        if let Some(entry) = HIGH_CONTRAST.iter().find(|(n, _, _)| *n == name) {
            return Some(pick(entry));
        }
    }
    TOKENS.iter().find(|(n, _, _)| *n == name).map(pick)
}

/// The value of a token or of an alias of one (the names the stylesheets and
/// libadwaita read), in a style.
pub(crate) fn resolve(name: &str, dark: bool, contrast: bool) -> Option<&'static str> {
    let token = ADW_ALIASES
        .iter()
        .chain(LEGACY_ALIASES)
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, token)| token);
    value(token, dark, contrast)
}

fn is_accent(name: &str) -> bool {
    name.starts_with("accent_")
}

/// Defines `aliases` (those `keep` takes) as `@define-color`, and, from
/// libadwaita 1.6, as `--x-y` variables when `variables` is set.
fn alias_css(
    aliases: &[(&str, &str)],
    keep: impl Fn(&str) -> bool,
    variables: bool,
    (dark, modern, contrast): (bool, bool, bool),
) -> String {
    let mut css = String::new();
    let mut root = String::new();
    for (name, _) in aliases.iter().filter(|(name, _)| keep(name)) {
        let value = resolve(name, dark, contrast).unwrap_or("transparent");
        css.push_str(&format!("@define-color {name} {value};\n"));
        root.push_str(&format!("--{}: {value}; ", name.replace('_', "-")));
    }
    if modern && variables && !root.is_empty() {
        css.push_str(&format!(":root {{ {root}}}\n"));
    }
    css
}

/// The tokens as CSS for one style: `@define-color` always, `:root`
/// variables when libadwaita is 1.6+, the aliases the stylesheets and
/// libadwaita read (libadwaita's only outside high contrast, and not the
/// accent, [`accent_css`]), and in high contrast the extra rules.
pub(crate) fn css(dark: bool, modern: bool, contrast: bool) -> String {
    let mut css = String::new();
    let mut root = String::new();
    for (name, _, _) in TOKENS {
        let value = value(name, dark, contrast).unwrap_or("transparent");
        css.push_str(&format!("@define-color {name} {value};\n"));
        root.push_str(&format!("--{}: {value}; ", name.replace('_', "-")));
    }
    if modern {
        css.push_str(&format!(":root {{ {root}}}\n"));
    }
    let style = (dark, modern, contrast);
    css.push_str(&alias_css(LEGACY_ALIASES, |_| true, false, style));
    if !contrast {
        css.push_str(&alias_css(
            ADW_ALIASES,
            |name| !is_accent(name),
            true,
            style,
        ));
    }
    if contrast {
        css.push_str(HIGH_CONTRAST_RULES);
    }
    css
}

/// The accent part of libadwaita's names. It is loaded above the user's own
/// `gtk.css` as well as the system accent: a user stylesheet that sets
/// `--accent-bg-color` (as accent-colour tweaks do) otherwise turned
/// DeskLink's buttons, switches and links that colour while the rest stayed
/// DeskLink's. High contrast keeps libadwaita's.
pub(crate) fn accent_css(dark: bool, modern: bool, contrast: bool) -> String {
    if contrast {
        return String::new();
    }
    alias_css(ADW_ALIASES, is_accent, true, (dark, modern, contrast))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "#rrggbb" or "rgba(r,g,b,a)" as 0..1 channels and alpha.
    fn parse(colour: &str) -> ([f64; 3], f64) {
        if let Some(hex) = colour.strip_prefix('#') {
            let channel =
                |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
            return ([channel(0), channel(2), channel(4)], 1.0);
        }
        let inner = colour.trim_start_matches("rgba(").trim_end_matches(')');
        let parts: Vec<f64> = inner
            .split(',')
            .map(|part| part.trim().parse().unwrap())
            .collect();
        (
            [parts[0] / 255.0, parts[1] / 255.0, parts[2] / 255.0],
            parts[3],
        )
    }

    /// `name` as an opaque colour: a translucent one is painted over `under`.
    fn solid(name: &str, dark: bool, contrast: bool, under: [f64; 3]) -> [f64; 3] {
        let (rgb, alpha) = parse(value(name, dark, contrast).unwrap_or_else(|| panic!("{name}")));
        [0, 1, 2].map(|i| rgb[i] * alpha + under[i] * (1.0 - alpha))
    }

    fn luminance(rgb: [f64; 3]) -> f64 {
        let linear = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    }

    fn ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// Checks `fg` on `bg` in all three styles against the minimum for each
    /// (`high` is for high contrast, where the semantic colours reach 7).
    fn check(pairs: &[(&str, &str)], light_dark: f64, high: f64) {
        for (fg, bg) in pairs {
            for (dark, contrast) in [(false, false), (true, false), (false, true), (true, true)] {
                let ground = solid(bg, dark, contrast, [0.0; 3]);
                let r = ratio(solid(fg, dark, contrast, ground), ground);
                let wanted = if contrast { high } else { light_dark };
                assert!(
                    r >= wanted,
                    "{fg} on {bg} ({}{}) is {r:.2}:1, wanted {wanted}",
                    if dark { "dark" } else { "light" },
                    if contrast { ", high contrast" } else { "" }
                );
            }
        }
    }

    const GROUNDS: [&str; 4] = ["dl_bg", "dl_sidebar", "dl_surface", "dl_surface_2"];

    #[test]
    fn names_are_unique_dl_names_with_a_value_per_style() {
        let mut seen = std::collections::HashSet::new();
        // `alpha(currentColor, x)` and `transparent` follow the text colour.
        let plain = |value: &str| {
            if !value.starts_with("alpha(") && value != "transparent" {
                parse(value);
            }
        };
        for (name, light, dark) in TOKENS {
            assert!(name.starts_with("dl_"), "{name}");
            assert!(seen.insert(*name), "{name} twice");
            plain(light);
            plain(dark);
        }
        for (name, light, dark) in HIGH_CONTRAST {
            assert!(seen.contains(name), "{name} is not a token");
            plain(light);
            plain(dark);
        }
    }

    /// Every alias names a real token, none repeats, and none shadows a token.
    #[test]
    fn aliases_name_tokens_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for (alias, token) in ADW_ALIASES.iter().chain(LEGACY_ALIASES) {
            assert!(!alias.starts_with("dl_"), "{alias}");
            assert!(seen.insert(*alias), "{alias} twice");
            assert!(
                TOKENS.iter().any(|(n, _, _)| n == token),
                "{alias}: {token}"
            );
        }
    }

    /// The look of the windows not redesigned yet is value for value what the
    /// old palette set (the merge of the two token systems changed no colour
    /// but `success_color`, one step in light, and `coral_bg`, unused).
    #[test]
    fn the_aliases_keep_the_old_palette_values() {
        for (name, light, dark) in [
            ("window_bg_color", "#f7f7f4", "#131315"),
            ("sidebar_bg_color", "#efefeb", "#17171a"),
            ("secondary_sidebar_bg_color", "#f3f3f0", "#151518"),
            ("accent_bg_color", "#3b63e6", "#7c95ff"),
            ("accent_color", "#2f55d4", "#98abff"),
            ("error_color", "#c93030", "#ff6b6b"),
            ("warning_color", "#9a6a00", "#ffc24d"),
            ("text_dim", "#6b6b73", "#a1a1aa"),
            ("text_faint", "#6c6c74", "#8c8c95"),
            ("mint", "#0f9b72", "#3fd1a2"),
            ("coral", "#e5533d", "#ff7c66"),
            ("surface_2", "rgba(0,0,0,0.055)", "rgba(255,255,255,0.08)"),
            ("terminal_bg", "#0e0f11", "#0e0f11"),
        ] {
            assert_eq!(resolve(name, false, false), Some(light), "{name}");
            assert_eq!(resolve(name, true, false), Some(dark), "{name}");
        }
        // High contrast: strokes and dim text follow the text colour.
        assert_eq!(
            resolve("text_dim", false, true),
            Some("alpha(currentColor, 0.85)")
        );
        let high = css(false, true, true);
        assert!(
            !high.contains("window_bg_color"),
            "libadwaita keeps its own"
        );
        assert!(accent_css(false, true, true).is_empty());
        assert!(accent_css(false, true, false).contains("--accent-bg-color: #3b63e6;"));
        assert!(!css(false, true, false).contains("accent_bg_color"));
    }

    /// Text reads at 4.5:1 or more on every ground (7:1 in high contrast).
    #[test]
    fn text_tokens_meet_4_5_to_1_on_every_ground() {
        let mut pairs = Vec::new();
        for text in ["dl_text", "dl_text_dim", "dl_hint"] {
            for ground in GROUNDS {
                pairs.push((text, ground));
            }
        }
        for text in [
            "dl_accent_text",
            "dl_success_text",
            "dl_warn_text",
            "dl_error_text",
            "dl_live_text",
        ] {
            pairs.push((text, "dl_bg"));
            pairs.push((text, "dl_surface"));
        }
        check(&pairs, 4.5, 7.0);
    }

    /// Text on its own container, the filled buttons and the toast.
    #[test]
    fn container_and_fill_pairs_meet_4_5_to_1() {
        check(
            &[
                ("dl_on_accent_container", "dl_accent_container"),
                ("dl_accent_text", "dl_accent_container"),
                ("dl_on_success_container", "dl_success_container"),
                ("dl_on_warn_container", "dl_warn_container"),
                ("dl_on_error_container", "dl_error_container"),
                ("dl_on_live_container", "dl_live_container"),
                ("dl_on_accent", "dl_accent"),
                ("dl_on_error", "dl_error"),
                ("dl_on_inverse", "dl_inverse"),
            ],
            4.5,
            // High contrast keeps the fills; their text is at least AA.
            4.5,
        );
    }

    /// Graphics (the outline of a field, a status dot, the focus ring) read
    /// at 3:1 or more on the grounds they sit on (WCAG 1.4.11).
    #[test]
    fn graphics_meet_3_to_1() {
        let mut pairs = vec![
            ("dl_outline", "dl_bg"),
            ("dl_outline", "dl_surface"),
            ("dl_accent_text", "dl_bg"),
            ("dl_accent_text", "dl_surface"),
            // Glyphs only (never text): 3.2:1 on a card.
            ("dl_text_faint", "dl_surface"),
        ];
        for dot in ["dl_success", "dl_error", "dl_live"] {
            pairs.push((dot, "dl_surface"));
        }
        check(&pairs, 3.0, 3.0);
    }

    /// The amber fill is a dot beside a word, so it is held to the dot rule
    /// on the card only in dark, and by its word everywhere (warn_text is
    /// checked above); this pins what the light fill really measures.
    #[test]
    fn the_light_amber_dot_is_a_known_2_5_to_1_graphic() {
        let r = ratio(
            solid("dl_warn", false, false, [0.0; 3]),
            solid("dl_surface", false, false, [0.0; 3]),
        );
        assert!((2.0..3.0).contains(&r), "warn dot is {r:.2}:1");
        let dark = ratio(
            solid("dl_warn", true, false, [0.0; 3]),
            solid("dl_surface", true, false, [0.0; 3]),
        );
        assert!(dark >= 3.0, "{dark:.2}");
    }

    #[test]
    fn css_defines_every_token_and_high_contrast_swaps_values() {
        let light = css(false, true, false);
        let dark = css(true, true, false);
        let high = css(false, true, true);
        for (name, _, _) in TOKENS {
            assert!(light.contains(&format!("@define-color {name} ")), "{name}");
            assert!(light.contains(&format!("--{}:", name.replace('_', "-"))));
        }
        assert!(light.contains("@define-color dl_accent #2f52d0;"));
        assert!(dark.contains("@define-color dl_accent #a9b8ff;"));
        assert!(high.contains("@define-color dl_text #000000;"));
        assert!(high.contains(".dl-card"));
        assert!(
            !light.contains(".dl-card"),
            "the extra rules are high contrast only"
        );
        assert!(!css(false, false, false).contains(":root"));
    }
}
