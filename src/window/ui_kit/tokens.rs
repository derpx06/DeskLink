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

/// (name, light, dark): the computer app's column of
/// `.tools/overnight/design-tokens.md` (GNOME style: flat surfaces, no
/// shadows or glows). The phone has its own Material 3 column.
pub(crate) const TOKENS: &[(&str, &str, &str)] = &[
    // bg (content), side, surface (groups, panels), raised (buttons, fills).
    ("dl_bg", "#fafafa", "#161619"),
    ("dl_sidebar", "#ebebeb", "#111114"),
    ("dl_surface", "#ffffff", "#212124"),
    ("dl_surface_2", "#f0f0f0", "#2c2c30"),
    // An inner split view's list (Notes): between the sidebar and the window.
    ("dl_sidebar_2", "#f2f2f2", "#131316"),
    // line: the hairline, decorative. outline: fields, the switch's off
    // track (3:1).
    ("dl_hairline", "rgba(0,0,0,0.10)", "rgba(255,255,255,0.07)"),
    (
        "dl_hairline_strong",
        "rgba(0,0,0,0.18)",
        "rgba(255,255,255,0.13)",
    ),
    ("dl_outline", "#8a8a8a", "#76767a"),
    // text, text2, text3; text_faint is for glyphs only, never text.
    ("dl_text", "#1c1c1c", "#e2e3e6"),
    ("dl_text_dim", "#5a5a5a", "#a4a4a8"),
    ("dl_hint", "#666666", "#98989b"),
    ("dl_text_faint", "#8f8f97", "#747477"),
    // inverse / onInverse: the toast.
    ("dl_inverse", "#323232", "#dddee1"),
    ("dl_on_inverse", "#f2f2f2", "#161618"),
    // accent: the primary button (white text, 4.77:1); accent_text for text
    // and icons; accent_fill for the switch, selection ring and progress (a
    // shape: 3.8:1); the system accent colour replaces it where libadwaita
    // 1.6 reports one (see `set_system_accent`).
    ("dl_accent", "#1c71d8", "#1c71d8"),
    ("dl_on_accent", "#ffffff", "#ffffff"),
    ("dl_accent_text", "#1a64c0", "#78aeed"),
    ("dl_accent_fill", "#3584e4", "#3584e4"),
    ("dl_accent_container", "#e4ecf7", "#2c353f"),
    ("dl_on_accent_container", "#1a5fb4", "#78aeed"),
    // ok = connected, done.
    ("dl_success", "#0a6b42", "#82cb9b"),
    ("dl_success_text", "#0a6b42", "#82cb9b"),
    ("dl_success_container", "#e2eee9", "#1a2b20"),
    ("dl_on_success_container", "#0a6b42", "#82cb9b"),
    // warn = waiting on you.
    ("dl_warn", "#7d5200", "#d8b260"),
    ("dl_warn_text", "#7d5200", "#d8b260"),
    ("dl_warn_container", "#f2e9da", "#2e2513"),
    ("dl_on_warn_container", "#7d5200", "#d8b260"),
    // bad = failed, stop, unpair. error_fill: the solid button (white text).
    ("dl_error", "#c01c28", "#f19e97"),
    ("dl_on_error", "#2b1412", "#2b1412"),
    ("dl_error_fill", "#e3928b", "#e3928b"),
    ("dl_error_text", "#c01c28", "#f19e97"),
    ("dl_error_container", "#f5e6e7", "#34211f"),
    ("dl_on_error_container", "#c01c28", "#f19e97"),
    // live = the other device is using this one. Always with an End.
    ("dl_live", "#a84300", "#eca56f"),
    ("dl_live_text", "#a84300", "#eca56f"),
    ("dl_live_container", "#f5e8df", "#332216"),
    ("dl_on_live_container", "#a84300", "#eca56f"),
    (
        "dl_live_edge",
        "rgba(168,67,0,0.25)",
        "rgba(236,165,111,0.28)",
    ),
    // Soft tints for a tile's icon square (Home's quick actions): the fill
    // and the glyph on it (>= 4.5:1; 7:1 in high contrast).
    ("dl_tint_blue", "#dbe4ff", "#1c293f"),
    ("dl_tint_blue_fg", "#2f55b8", "#a4c6fc"),
    ("dl_tint_pink", "#ffdce9", "#391f2c"),
    ("dl_tint_pink_fg", "#a8326a", "#efaecc"),
    ("dl_tint_green", "#cdf2df", "#152f1f"),
    ("dl_tint_green_fg", "#13744c", "#98d5ac"),
    ("dl_tint_amber", "#ffe9b8", "#33270c"),
    ("dl_tint_amber_fg", "#8a5a00", "#ddc084"),
    ("dl_tint_purple", "#e8dcff", "#2e233b"),
    ("dl_tint_purple_fg", "#6a43b8", "#d1b7f1"),
    ("dl_tint_grey", "#e6e6ea", "#2d2e30"),
    ("dl_tint_grey_fg", "#3a3a40", "#dddee1"),
    // An app's initial tile on a notification: six solid fills, white text
    // on each (>= 4.5:1), the same in both styles.
    ("dl_av_0", "#266741", "#266741"),
    ("dl_av_1", "#39588a", "#39588a"),
    ("dl_av_2", "#7d415f", "#7d415f"),
    ("dl_av_3", "#644a80", "#644a80"),
    ("dl_av_4", "#784e14", "#784e14"),
    ("dl_av_5", "#525864", "#525864"),
    ("dl_av_text", "#ffffff", "#ffffff"),
    // The edge of cards, tiles and fields: the hairline, a solid line in
    // high contrast (see HIGH_CONTRAST below).
    ("dl_edge", "rgba(0,0,0,0.10)", "rgba(255,255,255,0.07)"),
    // Text on a solid status fill (libadwaita's success/warning fills).
    ("dl_on_fill", "#ffffff", "#161618"),
    // Flat: a card has no shadow in either style.
    ("dl_card_shadow", "transparent", "transparent"),
    // Mango's soft glow in a card's top-left corner; none in the system look.
    ("dl_card_glow", "transparent", "transparent"),
    // The inset panel's top-left highlight edge and the shadow under it:
    // dark only a lit edge (light keeps its soft hairline look: no edge).
    (
        "dl_panel_hi",
        "rgba(255,255,255,0)",
        "rgba(255,255,255,0.09)",
    ),
    ("dl_panel_shadow", "rgba(14,15,17,0.6)", "rgba(0,0,0,0.7)"),
    // The terminal stays dark in both styles: it is the hero object.
    ("dl_terminal_bg", "#0e0f11", "#0e0f11"),
    ("dl_terminal_fg", "#d9dbe0", "#d9dbe0"),
    ("dl_terminal_lines", "#8b9099", "#8b9099"),
    ("dl_terminal_dim", "#7c818b", "#7c818b"),
    ("dl_terminal_prompt", "#86d3a8", "#86d3a8"),
    ("dl_terminal_coral", "#ff9a88", "#ff9a88"),
    // The 16 ANSI colours of a terminal preview, drawn on `dl_terminal_bg`
    // (dark in both styles, so one column): each >= 4.5:1 there. "Black" is a
    // readable grey, never invisible.
    ("dl_ansi_0", "#8b919c", "#8b919c"),
    ("dl_ansi_1", "#ff7b72", "#ff7b72"),
    ("dl_ansi_2", "#7ee787", "#7ee787"),
    ("dl_ansi_3", "#f2cc60", "#f2cc60"),
    ("dl_ansi_4", "#79b8ff", "#79b8ff"),
    ("dl_ansi_5", "#d2a8ff", "#d2a8ff"),
    ("dl_ansi_6", "#56d4dd", "#56d4dd"),
    ("dl_ansi_7", "#d9dbe0", "#d9dbe0"),
    ("dl_ansi_8", "#a0a6b1", "#a0a6b1"),
    ("dl_ansi_9", "#ffa198", "#ffa198"),
    ("dl_ansi_10", "#a5f3b0", "#a5f3b0"),
    ("dl_ansi_11", "#ffe08a", "#ffe08a"),
    ("dl_ansi_12", "#a5d6ff", "#a5d6ff"),
    ("dl_ansi_13", "#e6ccff", "#e6ccff"),
    ("dl_ansi_14", "#8de9ef", "#8de9ef"),
    ("dl_ansi_15", "#ffffff", "#ffffff"),
    // The Files viewer's stage: dark in both styles, like the terminal.
    ("dl_stage", "#111214", "#111214"),
    ("dl_on_stage", "#f2f2f3", "#f2f2f3"),
    ("dl_on_stage_dim", "#b4b4bd", "#b4b4bd"),
    ("dl_stage_raised", "#1d1e22", "#1d1e22"),
    ("dl_stage_ring", "#a9b8ff", "#a9b8ff"),
];

/// A named look ("Theme" in Settings): the palette of grounds, surfaces,
/// text, lines, status colours and the shell's wash. The accent is separate
/// (a swatch, Custom or System) and works on any of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Theme {
    /// The default, called Ink: the phone's ink-and-glass look (`MANGO`).
    Mango,
    /// The earlier look: a gradient wash and surfaces tinted by the accent.
    Classic,
    /// Plain greys, no tint at all: the accent is the only colour.
    Neutral,
    /// libadwaita's plain surfaces and the system's own accent.
    System,
}

impl Theme {
    pub(crate) const ALL: [Theme; 4] =
        [Theme::Mango, Theme::Classic, Theme::Neutral, Theme::System];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Theme::Mango => "mango",
            Theme::Classic => "classic",
            Theme::Neutral => "neutral",
            Theme::System => "system",
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Theme::Mango => "Ink",
            Theme::Classic => "Classic",
            Theme::Neutral => "Neutral",
            Theme::System => "System look",
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.id() == id.trim())
    }
}

#[cfg(not(test))]
static THEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

// Tests run in parallel: each test thread keeps its own theme.
#[cfg(test)]
thread_local! {
    static THEME: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The theme in force (Mango until one is chosen or loaded).
pub(crate) fn theme() -> Theme {
    #[cfg(not(test))]
    let at = THEME.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let at = THEME.with(std::cell::Cell::get);
    Theme::ALL[usize::from(at).min(3)]
}

pub(crate) fn set_theme(theme: Theme) {
    let at = Theme::ALL.iter().position(|t| *t == theme).unwrap_or(0) as u8;
    #[cfg(not(test))]
    THEME.store(at, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    THEME.with(|cell| cell.set(at));
}

/// The look of the shell when the system look is not in force.
fn look() -> Theme {
    match theme() {
        Theme::System => Theme::Mango,
        other => other,
    }
}

/// Neutral's own shell tokens (plain greys: no mango, no accent): the wash
/// from a faintly lighter top left to the deepest corner, and the panel.
pub(crate) const NEUTRAL: &[(&str, &str, &str)] = &[
    ("dl_panel", "#ffffff", "#1c1d20"),
    ("dl_window_tint", "#f3f3f4", "#1e1e21"),
    ("dl_window_tint_2", "#e8e8ea", "#0e0e11"),
];

/// Ink (the `Theme::Mango` variant, the default; `docs/DESIGN-TOKENS.md`): the
/// phone's design contract on the desk. Replaces the neutral value of a token
/// (name, light, dark) unless the system look or high contrast is in force.
/// Dark: ink ground #0a0c11 with neutral glass surfaces, hairlines and the
/// soft blue / teal / violet glows behind everything; light: warm paper
/// #f6f4f0. Surfaces are solid approximations of the phone's translucent
/// glass (cheaper to paint, and the contrast tests need solid grounds).
pub(crate) const MANGO: &[(&str, &str, &str)] = &[
    ("dl_bg", "#f6f4f0", "#0a0c11"),
    ("dl_sidebar", "#f6f4f0", "#0a0c11"),
    ("dl_surface", "#fcfbf8", "#161920"),
    ("dl_surface_2", "#ece8e1", "#1f232b"),
    ("dl_sidebar_2", "#f1eee9", "#0d0f15"),
    ("dl_panel", "#f6f4f0", "#0a0c11"),
    ("dl_panel_fill", "transparent", "transparent"),
    ("dl_panel_edge", "transparent", "transparent"),
    ("dl_window_tint", "#f8f6f2", "#0e1119"),
    ("dl_window_tint_2", "#f2efe9", "#090b0f"),
    ("dl_text", "#15181f", "#f1f3f8"),
    ("dl_text_dim", "#5a6173", "#a2a9bb"),
    ("dl_hint", "#5c6374", "#8f97ac"),
    ("dl_text_faint", "#99a0b0", "#69718a"),
    ("dl_outline", "#858c9d", "#6b7389"),
    ("dl_inverse", "#232733", "#e7eaf2"),
    ("dl_on_inverse", "#f4f5f8", "#10131a"),
    ("dl_on_fill", "#ffffff", "#071230"),
    ("dl_success", "#0d6e4c", "#5fe0b0"),
    ("dl_success_text", "#0d6e4c", "#5fe0b0"),
    ("dl_success_container", "#dcefe8", "#10261f"),
    ("dl_on_success_container", "#0d6e4c", "#5fe0b0"),
    ("dl_warn", "#845200", "#ffc16b"),
    ("dl_warn_text", "#845200", "#ffc16b"),
    ("dl_warn_container", "#f5e8d0", "#2a2111"),
    ("dl_on_warn_container", "#845200", "#ffc16b"),
    ("dl_error", "#a82f2f", "#ff8585"),
    ("dl_error_text", "#a82f2f", "#ff8585"),
    ("dl_error_container", "#f8e0e0", "#2e1a1b"),
    ("dl_on_error_container", "#a82f2f", "#ff8585"),
    ("dl_live", "#964600", "#ffa56b"),
    ("dl_live_text", "#964600", "#ffa56b"),
    ("dl_live_container", "#f8e6d6", "#2a1c12"),
    ("dl_on_live_container", "#964600", "#ffa56b"),
    ("dl_error_fill", "#b63a3a", "#ff8585"),
    ("dl_on_error", "#ffffff", "#2a1010"),
    // Icon tiles: the hue at 11 % over the ground, the glyph 82 % hue.
    ("dl_tint_blue", "#dee6f6", "#11192a"),
    ("dl_tint_blue_fg", "#2f55b8", "#6c9af7"),
    ("dl_tint_pink", "#f6dfe6", "#21141d"),
    ("dl_tint_pink_fg", "#a42f5b", "#e36e91"),
    ("dl_tint_green", "#d9eee9", "#0c1d1f"),
    ("dl_tint_green_fg", "#0d6652", "#40b69f"),
    ("dl_tint_amber", "#f4e6d0", "#221b14"),
    ("dl_tint_amber_fg", "#845200", "#e3a650"),
    ("dl_tint_purple", "#e6e0f7", "#18172a"),
    ("dl_tint_purple_fg", "#5b3fc0", "#9d84f1"),
    ("dl_tint_grey", "#e6e4e1", "#181b22"),
    ("dl_tint_grey_fg", "#3a3f4c", "#c9cfdc"),
    ("dl_av_0", "#1f6b4c", "#1f6b4c"),
    ("dl_av_1", "#2f5aa8", "#2f5aa8"),
    ("dl_av_2", "#8a3f63", "#8a3f63"),
    ("dl_av_3", "#5f48a8", "#5f48a8"),
    ("dl_av_4", "#80510f", "#80510f"),
    ("dl_av_5", "#4f5668", "#4f5668"),
    ("dl_panel_hi", "rgba(255,255,255,0)", "rgba(255,255,255,0)"),
    ("dl_card_glow", "transparent", "transparent"),
    ("dl_panel_shadow", "rgba(40,44,60,0)", "rgba(0,0,0,0)"),
    (
        "dl_hairline",
        "rgba(24,28,40,0.09)",
        "rgba(255,255,255,0.09)",
    ),
    (
        "dl_hairline_strong",
        "rgba(24,28,40,0.16)",
        "rgba(255,255,255,0.15)",
    ),
    ("dl_edge", "rgba(24,28,40,0.09)", "rgba(255,255,255,0.09)"),
    (
        "dl_live_edge",
        "rgba(150,70,0,0.25)",
        "rgba(255,165,107,0.28)",
    ),
    // The page glow, fixed behind everything (`window.dl-shell`): the accent
    // top left, teal on the right, violet bottom left. None elsewhere.
    (
        "dl_glow_a",
        "alpha(@dl_accent, 0.20)",
        "alpha(@dl_accent, 0.30)",
    ),
    (
        "dl_glow_b",
        "rgba(40,170,150,0.12)",
        "rgba(80,210,190,0.16)",
    ),
    (
        "dl_glow_c",
        "rgba(139,108,240,0.07)",
        "rgba(139,108,240,0.12)",
    ),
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
    ("secondary_sidebar_bg_color", "dl_sidebar_2"),
    ("secondary_sidebar_fg_color", "dl_text"),
    ("secondary_sidebar_backdrop_color", "dl_sidebar_2"),
    ("popover_bg_color", "dl_surface"),
    ("popover_fg_color", "dl_text"),
    ("dialog_bg_color", "dl_surface"),
    ("dialog_fg_color", "dl_text"),
    ("accent_bg_color", "dl_accent"),
    ("accent_fg_color", "dl_on_accent"),
    ("accent_color", "dl_accent_text"),
    ("success_bg_color", "dl_success"),
    ("success_fg_color", "dl_on_fill"),
    ("success_color", "dl_success_text"),
    ("warning_bg_color", "dl_warn"),
    ("warning_fg_color", "dl_on_fill"),
    ("warning_color", "dl_warn_text"),
    ("error_bg_color", "dl_error_fill"),
    ("error_fg_color", "dl_on_error"),
    ("error_color", "dl_error"),
    ("destructive_bg_color", "dl_error_fill"),
    ("destructive_fg_color", "dl_on_error"),
    ("destructive_color", "dl_error"),
];

/// The names `style.css`, `files-ui.css` and `wave-c.css` read (the design's
/// `k`, `l`, `t2`, `m`, `o`... names), as aliases of tokens.
pub(crate) const LEGACY_ALIASES: &[(&str, &str)] = &[
    ("surface_2", "dl_surface_2"),
    ("hairline", "dl_hairline"),
    ("hairline_strong", "dl_hairline_strong"),
    ("text_dim", "dl_text_dim"),
    ("text_faint", "dl_hint"),
    ("mint", "dl_success"),
    ("coral", "dl_live"),
    ("coral_text", "dl_live_text"),
    ("coral_bg", "dl_live_container"),
    ("coral_border", "dl_live_edge"),
    ("amber", "dl_warn_text"),
    ("avatar_bg", "dl_accent_container"),
    ("avatar_fg", "dl_on_accent_container"),
    ("danger", "dl_error"),
    ("danger_bg", "dl_error_container"),
    ("card_edge", "dl_edge"),
    ("card_shadow_near", "dl_card_shadow"),
    ("terminal_bg", "dl_terminal_bg"),
    ("terminal_fg", "dl_terminal_fg"),
    ("terminal_lines", "dl_terminal_lines"),
    ("terminal_dim", "dl_terminal_dim"),
    ("terminal_prompt", "dl_terminal_prompt"),
    ("terminal_coral", "dl_terminal_coral"),
];

/// High contrast: (name, light, dark) replacing the value above. The dark
/// column is the spec's; text goes to black/white and the semantic text
/// colours to at least 7:1; edges become solid.
pub(crate) const HIGH_CONTRAST: &[(&str, &str, &str)] = &[
    ("dl_bg", "#ffffff", "#000000"),
    ("dl_sidebar", "#ffffff", "#000000"),
    ("dl_sidebar_2", "#ffffff", "#000000"),
    ("dl_surface", "#ffffff", "#0a0a0a"),
    ("dl_surface_2", "#f0f0f0", "#161616"),
    ("dl_text", "#000000", "#ffffff"),
    ("dl_text_dim", "#3a3a40", "#ececec"),
    ("dl_hint", "#3a3a40", "#d6d6d6"),
    ("dl_outline", "#000000", "#bdbdbd"),
    ("dl_hairline", "#3a3a40", "#d0d0d8"),
    ("dl_hairline_strong", "#3a3a40", "#d0d0d8"),
    ("dl_edge", "#000000", "#ffffff"),
    ("dl_accent", "#1a5fb4", "#1a5fb4"),
    ("dl_accent_fill", "#1a5fb4", "#5a9dff"),
    ("dl_accent_text", "#124a96", "#a9d0ff"),
    ("dl_on_accent_container", "#124a96", "#a9d0ff"),
    ("dl_success", "#005a3f", "#7dffb4"),
    ("dl_success_text", "#005a3f", "#7dffb4"),
    ("dl_on_success_container", "#005a3f", "#7dffb4"),
    ("dl_warn", "#6b4300", "#ffd270"),
    ("dl_warn_text", "#6b4300", "#ffd270"),
    ("dl_on_warn_container", "#6b4300", "#ffd270"),
    ("dl_error", "#8f1111", "#ffa3a3"),
    ("dl_error_fill", "#a30000", "#a30000"),
    ("dl_error_text", "#8f1111", "#ffa3a3"),
    ("dl_on_error_container", "#8f1111", "#ffa3a3"),
    ("dl_live", "#8a2a18", "#ffb87a"),
    ("dl_live_text", "#8a2a18", "#ffb87a"),
    ("dl_on_live_container", "#8a2a18", "#ffb87a"),
    ("dl_tint_blue_fg", "#123f99", "#b9d2ff"),
    ("dl_tint_pink_fg", "#7e1f4d", "#ffc4dc"),
    ("dl_tint_green_fg", "#00502f", "#a0f0c8"),
    ("dl_tint_amber_fg", "#5e3d00", "#ffd98a"),
    ("dl_tint_purple_fg", "#4a2a94", "#dccbff"),
    ("dl_tint_grey_fg", "#000000", "#ffffff"),
    ("dl_live_edge", "#8a2a18", "#ffb87a"),
];

/// Extra rules in high contrast only (GTK CSS has no contrast media query
/// on libadwaita 1.5): every card, tile, field and chip gets a solid 1.5 px
/// edge, and tonal fills become outlines.
pub(crate) const HIGH_CONTRAST_RULES: &str = "\
.dl-card, .dl-tile, .dl-quick, .dl-quick-tile, .dl-band, .dl-chip-face, .dl-segmented, .dl-pill, .dl-btn-outline, .dl-btn-tonal, .dl-row-group {\
 box-shadow: 0 0 0 1.5px @dl_edge; }\n\
.dl-tile, .dl-quick, .dl-quick-tile, .dl-chip-face, .dl-btn-tonal, .dl-pill { background-image: none; background-color: transparent; }\n\
.dl-tile.primary { background-color: @dl_accent; }\n\
.dl-device-card, .home-widget, .dl-banner, .home-note { box-shadow: 0 0 0 1.5px @dl_edge; background-image: none; }\n\
.dl-now-playing, .home-clip { box-shadow: inset 0 0 0 1.5px @dl_edge; }\n\
switch { box-shadow: inset 0 0 0 1.5px @dl_edge; }\n\
switch:checked { background-color: @dl_accent_fill; }\n\
switch:checked > slider { background-color: @dl_bg; }\n\
.dl-panel { box-shadow: none; border: 1.5px solid @dl_edge; }\n\
.navigation-sidebar > row:selected, .dl-side-search, menubutton.device-card > button { box-shadow: inset 0 0 0 1.5px @dl_edge; }\n";

/// The shell's tint (`window.dl-shell` in `style.css`): the window and the
/// sidebar are one soft wash of the accent over a neutral ground, a gentle
/// gradient from `dl_window_tint` (top left) to `dl_window_tint_2`. These are
/// colour expressions over `@dl_accent`, not literals, so they follow the
/// accent colour whichever way it is set; high contrast has no wash (the
/// plain `dl_bg`, for the panel too). (name, light, dark.)
const SHELL_TINT: &[(&str, &str, &str)] = &[
    // The panel and the selected page's pill: raised above the wash, a breath of it.
    (
        "dl_panel",
        "mix(#ffffff, @dl_accent, 0.01)",
        "mix(#1c1d20, @dl_accent, 0.03)",
    ),
    (
        "dl_window_tint",
        "mix(#f6f6f8, @dl_accent, 0.05)",
        "mix(#1e1e21, @dl_accent, 0.08)",
    ),
    (
        "dl_window_tint_2",
        "mix(#f1f1f4, @dl_accent, 0.08)",
        "mix(#0e0e11, @dl_accent, 0.06)",
    ),
    // `dl_card_glow`: the Home hero's soft glow, the only hue gradient left
    // (cards, rows and dialogs are flat). Transparent in high contrast and
    // the system look.
    (
        "dl_card_glow",
        "alpha(@dl_accent, 0.08)",
        "alpha(@dl_accent, 0.10)",
    ),
    // The panel's fill (Ink makes it transparent: the page sits on the ground).
    (
        "dl_panel_fill",
        "mix(#ffffff, @dl_accent, 0.01)",
        "mix(#1c1d20, @dl_accent, 0.03)",
    ),
    // The panel's edge: a hairline, none in Ink (the page sits on the ground).
    ("dl_panel_edge", "@dl_hairline", "@dl_hairline"),
    // The page glow: Ink only (see `MANGO`).
    ("dl_glow_a", "transparent", "transparent"),
    ("dl_glow_b", "transparent", "transparent"),
    ("dl_glow_c", "transparent", "transparent"),
];

/// `SHELL_TINT` as `@define-color` for one style.
fn shell_tint_css(theme: Theme, dark: bool, contrast: bool) -> String {
    SHELL_TINT
        .iter()
        .map(|(name, _, _)| {
            let value = value_th(theme, &super::accent::choice(), name, dark, contrast)
                .unwrap_or("transparent");
            format!("@define-color {name} {value};\n")
        })
        .collect()
}

/// The six accent tokens derived from the system accent, light and dark.
type SystemAccent = Option<[&'static [String; 6]; 2]>;

#[cfg(not(test))]
static SYSTEM_ACCENT: std::sync::Mutex<SystemAccent> = std::sync::Mutex::new(None);

// Tests run in parallel and one of them sets the system accent: each test
// thread keeps its own, so none reads another's.
#[cfg(test)]
thread_local! {
    static SYSTEM_ACCENT: std::cell::Cell<SystemAccent> = const { std::cell::Cell::new(None) };
}

fn system_accent() -> SystemAccent {
    #[cfg(not(test))]
    {
        *SYSTEM_ACCENT.lock().unwrap()
    }
    #[cfg(test)]
    {
        SYSTEM_ACCENT.with(std::cell::Cell::get)
    }
}

fn store_system_accent(set: SystemAccent) {
    #[cfg(not(test))]
    {
        *SYSTEM_ACCENT.lock().unwrap() = set;
    }
    #[cfg(test)]
    {
        SYSTEM_ACCENT.with(|cell| cell.set(set));
    }
}

/// The system look (the Theme card, a local preference): the window, sidebar
/// and panel are plain surfaces, the cards lose their tint and the accent is
/// the system's own. High contrast ignores every theme.
pub(crate) fn set_match_system(on: bool) {
    set_theme(if on {
        Theme::System
    } else if theme() == Theme::System {
        Theme::Mango
    } else {
        theme()
    });
}

pub(crate) fn match_system() -> bool {
    theme() == Theme::System
}

/// The accent choice in force: "system" while the system look is matched,
/// whatever was picked (the pick is kept for when it is turned off).
pub(crate) fn effective_choice() -> String {
    if match_system() {
        "system".into()
    } else {
        super::accent::choice()
    }
}

/// The accent colour the system reports (libadwaita 1.6+, as `#rrggbb`), or
/// `None` for the fallback blue above. "System" then goes through the same
/// tonal mapping as a swatch ([`super::accent::derive`]): all six accent
/// tokens (button, text, fill, container) and libadwaita's own accent names
/// follow it, so focus rings, links, selection and buttons are one family.
pub(crate) fn set_system_accent(hex: Option<String>) {
    // Leaked on purpose: the accent changes a few times a session at most.
    let set = hex.map(|hex| {
        [false, true].map(|dark| &*Box::leak(Box::new(super::accent::derive(&hex, dark))))
    });
    store_system_accent(set);
}

/// The value of `name` in a style, high contrast included.
pub(crate) fn value(name: &str, dark: bool, contrast: bool) -> Option<&'static str> {
    value_in(
        match_system(),
        &super::accent::choice(),
        name,
        dark,
        contrast,
    )
}

/// [`value`] under the accent choice `choice` ([`super::accent`]): a swatch
/// replaces the six accent tokens (and the system accent), except in high
/// contrast, which keeps its own.
pub(crate) fn value_with(
    choice: &str,
    name: &str,
    dark: bool,
    contrast: bool,
) -> Option<&'static str> {
    value_in(match_system(), choice, name, dark, contrast)
}

/// [`value_with`] with "Match the system look" given: the pick is ignored
/// and the shell is neutral.
pub(crate) fn value_in(
    matched: bool,
    choice: &str,
    name: &str,
    dark: bool,
    contrast: bool,
) -> Option<&'static str> {
    value_th(
        if matched { Theme::System } else { look() },
        choice,
        name,
        dark,
        contrast,
    )
}

/// The value of a token in a theme (the core of every lookup): the accent
/// names from the choice (the system's under the system look), high contrast
/// from its own table, then the theme's palette over the neutral base.
pub(crate) fn value_th(
    theme: Theme,
    choice: &str,
    name: &str,
    dark: bool,
    contrast: bool,
) -> Option<&'static str> {
    let matched = theme == Theme::System;
    let choice = if matched { "system" } else { choice };
    if !contrast {
        if let Some(at) = super::accent::NAMES.iter().position(|n| *n == name) {
            let set = super::accent::tokens(choice, dark).or_else(|| {
                let system = system_accent()?;
                (choice == "system").then(|| system[usize::from(dark)])
            });
            // No GNOME accent reported: dark takes the Blue swatch's tonal
            // set (the literal dark column is for the docs and high contrast).
            let set = set.or_else(|| {
                (dark && choice == "system")
                    .then(|| super::accent::tokens("blue", true))
                    .flatten()
            });
            if let Some(set) = set {
                return Some(set[at].as_str());
            }
        }
    }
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
    if theme == Theme::Mango && !contrast {
        if let Some(entry) = MANGO.iter().find(|(n, _, _)| *n == name) {
            return Some(pick(entry));
        }
    }
    if theme == Theme::Neutral && !contrast {
        if let Some(entry) = NEUTRAL.iter().find(|(n, _, _)| *n == name) {
            return Some(pick(entry));
        }
    }
    if let Some(entry) = SHELL_TINT.iter().find(|(n, _, _)| *n == name) {
        // The expression over the accent, or the plain ground in high contrast
        // (and, matching the system, the plain surfaces: the window is `dl_bg`,
        // the panel `dl_surface`).
        if (name == "dl_card_glow" && (contrast || matched)) || name.starts_with("dl_glow_") {
            return Some("transparent");
        }
        if name == "dl_panel_edge" {
            return Some(pick(entry));
        }
        let panel = matches!(name, "dl_panel" | "dl_panel_fill");
        return if contrast || (matched && !panel) {
            value_th(theme, choice, "dl_bg", dark, contrast)
        } else if matched {
            TOKENS.iter().find(|(n, _, _)| *n == "dl_surface").map(pick)
        } else {
            Some(pick(entry))
        };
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
        // The surfaces libadwaita draws itself (dialogs, popovers, views,
        // cards) carry the same breath of the accent as `dl_surface`, as a
        // concrete colour (the 1.6 variables cannot hold an expression).
        let value = tinted_alias(name, dark, contrast).unwrap_or_else(|| value.to_string());
        css.push_str(&format!("@define-color {name} {value};\n"));
        root.push_str(&format!("--{}: {value}; ", name.replace('_', "-")));
    }
    if modern && variables && !root.is_empty() {
        css.push_str(&format!(":root {{ {root}}}\n"));
    }
    css
}

/// How much of the accent the card surfaces carry (see [`css`]): `None` for
/// every other token.
fn surface_tint(name: &str, dark: bool) -> Option<&'static str> {
    match (name, dark) {
        ("dl_surface", false) => Some("0.02"),
        ("dl_surface", true) => Some("0.03"),
        ("dl_surface_2", false) => Some("0.04"),
        ("dl_surface_2", true) => Some("0.045"),
        _ => None,
    }
}

/// The alias of a tinted surface token as a hex colour: the token's value
/// with its share of the accent mixed in (what `css` writes as `mix()`).
fn tinted_alias(alias: &str, dark: bool, contrast: bool) -> Option<String> {
    use super::accent::{mix, parse_hex, to_hex};
    let token = ADW_ALIASES.iter().find(|(a, _)| *a == alias)?.1;
    let amount: f64 = surface_tint(token, dark)
        .filter(|_| !contrast && !match_system() && look() == Theme::Classic)?
        .parse()
        .ok()?;
    let base = parse_hex(value(token, dark, contrast)?);
    let accent = parse_hex(value("dl_accent", dark, contrast)?);
    Some(to_hex(mix(base, accent, amount)))
}

/// The tokens as CSS for one style: `@define-color` always, `:root`
/// variables when libadwaita is 1.6+, the aliases the stylesheets and
/// libadwaita read (libadwaita's only outside high contrast, and not the
/// accent, [`accent_css`]), and in high contrast the extra rules.
pub(crate) fn css(dark: bool, modern: bool, contrast: bool) -> String {
    css_in(match_system(), dark, modern, contrast)
}

/// [`css`] with "Match the system look" given.
pub(crate) fn css_in(matched: bool, dark: bool, modern: bool, contrast: bool) -> String {
    css_th(
        if matched { Theme::System } else { look() },
        dark,
        modern,
        contrast,
    )
}

/// [`css`] for a theme.
pub(crate) fn css_th(theme: Theme, dark: bool, modern: bool, contrast: bool) -> String {
    let mut css = String::new();
    let mut root = String::new();
    for (name, _, _) in TOKENS {
        let choice = super::accent::choice();
        let value = value_th(theme, &choice, name, dark, contrast).unwrap_or("transparent");
        // The cards and rows share the shell's tint: the neutral surface with a
        // breath of the accent, so the panel and what is on it are one colour
        // family (high contrast stays plain). The `:root` variable keeps the
        // plain value.
        let defined =
            match surface_tint(name, dark).filter(|_| !contrast && theme == Theme::Classic) {
                Some(amount) => format!("mix({value}, @dl_accent, {amount})"),
                None => value.to_string(),
            };
        css.push_str(&format!("@define-color {name} {defined};\n"));
        root.push_str(&format!("--{}: {value}; ", name.replace('_', "-")));
    }
    if modern {
        css.push_str(&format!(":root {{ {root}}}\n"));
    }
    css.push_str(&shell_tint_css(theme, dark, contrast));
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
    // Ours, the system accent included (tonally mapped): libadwaita's own
    // accent would be the raw system colour beside our buttons. Only the
    // "Match the system look" switch lets libadwaita's own accent stay.
    let system_look = modern && match_system() && system_accent().is_some();
    if contrast || system_look {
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

    /// A checked switch's track is 3:1 against the page and the surface in
    /// every style (`dl_accent` normally, `dl_accent_fill` in high
    /// contrast, where its knob is `dl_bg`).
    #[test]
    fn a_checked_switch_is_visible_in_every_style() {
        for ground in ["dl_bg", "dl_surface"] {
            for dark in [false, true] {
                let under = solid(ground, dark, false, [0.0; 3]);
                let r = ratio(solid("dl_accent", dark, false, under), under);
                assert!(r >= 3.0, "dl_accent on {ground} (dark {dark}) is {r:.2}");
            }
        }
        check(
            &[
                ("dl_accent_fill", "dl_bg"),
                ("dl_accent_fill", "dl_surface"),
            ],
            0.0,
            3.0,
        );
        check(&[("dl_bg", "dl_accent_fill")], 0.0, 3.0);
        assert!(HIGH_CONTRAST_RULES.contains("switch:checked > slider"));
        assert!(css(false, true, true).contains("switch:checked"));
    }

    /// The six tints: the glyph is 4.5:1 on its square in every style (7:1
    /// in high contrast); the initial tiles carry white at 4.5:1.
    #[test]
    fn tints_and_initial_tiles_read() {
        let tints = ["blue", "pink", "green", "amber", "purple", "grey"];
        for t in tints {
            for (dark, contrast) in [(false, false), (true, false), (false, true), (true, true)] {
                let (bg, fg) = (format!("dl_tint_{t}"), format!("dl_tint_{t}_fg"));
                let ground = solid(&bg, dark, contrast, [0.0; 3]);
                let r = ratio(solid(&fg, dark, contrast, ground), ground);
                let wanted = if contrast { 7.0 } else { 4.5 };
                assert!(r >= wanted, "{t} {dark} {contrast}: {r:.2}");
            }
        }
        for i in 0..6 {
            check(&[("dl_av_text", &format!("dl_av_{i}")[..])], 4.5, 4.5);
        }
    }

    /// A swatch replaces the accent tokens in light and dark, "system" and
    /// high contrast keep the defaults, and the accent stylesheet is loaded
    /// for a swatch even where the system reports an accent.
    #[test]
    fn a_swatch_replaces_the_accent_tokens_except_in_high_contrast() {
        for dark in [false, true] {
            assert_eq!(
                value_with("system", "dl_accent", dark, false),
                value("dl_accent", dark, false)
            );
            let red = value_with("red", "dl_accent", dark, false).unwrap();
            assert_ne!(Some(red), value_with("system", "dl_accent", dark, false));
            assert_eq!(red, super::super::accent::derive("#e62d42", dark)[0]);
            assert_eq!(
                value_with("red", "dl_accent", dark, true),
                value_with("system", "dl_accent", dark, true),
                "high contrast ignores the choice"
            );
            // Not an accent token: untouched.
            assert_eq!(
                value_with("red", "dl_bg", dark, false),
                value_with("system", "dl_bg", dark, false)
            );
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

    /// The old names still resolve, to the computer app's values.
    #[test]
    fn the_aliases_resolve_to_the_new_look() {
        // These pin the Classic look (the accent-tinted shell).
        set_theme(Theme::Classic);
        // Dark: the neutral "cinematic" palette (OKLCH, chroma <= 0.006 on
        // the ground; calm status tones at lightness ~0.78), and the accent
        // names follow the tonal Blue set (no GNOME accent reported here).
        let blue = super::super::accent::derive("#3584e4", true);
        for (name, light, dark) in [
            ("window_bg_color", "#fafafa", "#161619"),
            ("sidebar_bg_color", "#ebebeb", "#111114"),
            ("secondary_sidebar_bg_color", "#f2f2f2", "#131316"),
            ("accent_bg_color", "#1c71d8", blue[0].as_str()),
            ("accent_color", "#1a64c0", blue[2].as_str()),
            ("error_color", "#c01c28", "#f19e97"),
            ("warning_color", "#7d5200", "#d8b260"),
            ("text_dim", "#5a5a5a", "#a4a4a8"),
            ("text_faint", "#666666", "#98989b"),
            ("mint", "#0a6b42", "#82cb9b"),
            ("coral", "#a84300", "#eca56f"),
            ("surface_2", "#f0f0f0", "#2c2c30"),
            ("terminal_bg", "#0e0f11", "#0e0f11"),
        ] {
            assert_eq!(resolve(name, false, false), Some(light), "{name}");
            assert_eq!(resolve(name, true, false), Some(dark), "{name}");
        }
        assert_eq!(resolve("text_dim", true, true), Some("#ececec"));
        let high = css(false, true, true);
        assert!(
            !high.contains("window_bg_color"),
            "libadwaita keeps its own"
        );
        assert!(accent_css(false, true, true).is_empty());
        assert!(accent_css(false, true, false).contains("--accent-bg-color: #1c71d8;"));
        assert!(!css(false, true, false).contains("accent_bg_color"));
    }

    /// The system accent goes through the swatch mapping: every accent token
    /// and libadwaita's accent names follow it (one family), and the
    /// derived pairs keep their contrast.
    #[test]
    fn the_system_accent_maps_every_accent_token() {
        assert_eq!(value("dl_accent_fill", false, false), Some("#3584e4"));
        assert!(!accent_css(false, true, false).is_empty());
        set_system_accent(Some("#e66100".into()));
        let orange = super::super::accent::derive("#e66100", false);
        assert_eq!(
            value("dl_accent_fill", false, false),
            Some(orange[3].as_str())
        );
        assert_eq!(value("dl_accent", false, false), Some(orange[0].as_str()));
        assert_eq!(
            value("dl_accent_text", false, false),
            Some(orange[2].as_str())
        );
        let accent = accent_css(false, true, false);
        assert!(accent.contains(&format!("@define-color accent_bg_color {};", orange[0])));
        assert!(accent.contains(&format!("@define-color accent_color {};", orange[2])));
        assert_eq!(value("dl_accent_fill", false, true), Some("#1a5fb4"));
        set_system_accent(None);
        // Dark without a system accent: the tonal Blue set, not the light brand blue.
        assert_eq!(
            value("dl_accent_fill", true, false),
            Some(super::super::accent::derive("#3584e4", true)[3].as_str())
        );
    }

    /// Dialogs, popovers, views and cards (libadwaita's own surfaces) carry the
    /// card tint too, as a concrete colour: not the plain neutral surface.
    #[test]
    fn libadwaita_surfaces_carry_the_accent_tint() {
        // These pin the Classic look (the accent-tinted shell).
        set_theme(Theme::Classic);
        for dark in [false, true] {
            let plain = value("dl_surface", dark, false).unwrap();
            let sheet = css(dark, true, false);
            for alias in [
                "dialog_bg_color",
                "popover_bg_color",
                "view_bg_color",
                "card_bg_color",
            ] {
                let line = sheet
                    .lines()
                    .find(|l| l.starts_with(&format!("@define-color {alias} ")))
                    .unwrap();
                assert!(!line.contains(plain), "{alias} is still neutral: {line}");
            }
        }
        let flat = css(false, true, true);
        assert!(
            !flat.contains("dialog_bg_color"),
            "high contrast keeps libadwaita's"
        );
    }

    /// The shell's tint is an expression over the accent (so it follows it)
    /// and flat in high contrast.
    #[test]
    fn the_shell_tint_follows_the_accent_and_high_contrast_has_none() {
        // These pin the Classic look (the accent-tinted shell).
        set_theme(Theme::Classic);
        for dark in [false, true] {
            let tint = css(dark, true, false);
            assert!(tint.contains("@define-color dl_window_tint mix("), "{tint}");
            assert!(tint.contains("@dl_accent, 0."));
            assert!(tint.contains("@define-color dl_window_tint_2 mix("));
        }
        let flat = css(true, true, true);
        assert!(flat.contains("@define-color dl_window_tint #000000;"));
        assert!(flat.contains("@define-color dl_window_tint_2 #000000;"));
        assert!(!flat.contains("mix("));
        assert!(flat.contains(".dl-panel { box-shadow: none;"));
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
        assert!(light.contains("@define-color dl_accent #1c71d8;"));
        assert!(dark.contains(&format!(
            "@define-color dl_accent_text {};",
            super::super::accent::derive("#3584e4", true)[2]
        )));
        assert!(high.contains("@define-color dl_text #000000;"));
        assert!(high.contains(".dl-card"));
        assert!(
            !light.contains(".dl-card"),
            "the extra rules are high contrast only"
        );
        assert!(!css(false, false, false).contains(":root"));
    }

    /// "Match the system look": the shell and panel are plain neutral
    /// surfaces, the cards lose their breath of the accent and the accent is
    /// the system's, whatever swatch was picked; off, the tinted look stays;
    /// high contrast is the same either way.
    #[test]
    fn matching_the_system_look_makes_the_shell_neutral() {
        // These pin the Classic look (the accent-tinted shell).
        set_theme(Theme::Classic);
        for dark in [false, true] {
            let on = css_in(true, dark, true, false);
            let off = css_in(false, dark, true, false);
            let bg = value_in(true, "purple", "dl_bg", dark, false).unwrap();
            let surface = value_in(true, "purple", "dl_surface", dark, false).unwrap();
            assert!(
                on.contains(&format!("@define-color dl_window_tint {bg};")),
                "{on}"
            );
            assert!(on.contains(&format!("@define-color dl_window_tint_2 {bg};")));
            assert!(on.contains(&format!("@define-color dl_panel {surface};")));
            assert!(
                on.contains(&format!("@define-color dl_surface {surface};")),
                "no wash"
            );
            assert!(!on.contains("mix("), "nothing tinted");
            assert!(
                off.contains("@define-color dl_window_tint mix(")
                    && off.contains("dl_surface mix(")
            );
            // The pick is ignored while matched, and kept for later.
            for name in super::super::accent::NAMES {
                assert_eq!(
                    value_in(true, "purple", name, dark, false),
                    value_in(false, "system", name, dark, false),
                    "{name}"
                );
            }
            assert_ne!(
                value_in(false, "purple", "dl_accent", dark, false),
                value_in(true, "purple", "dl_accent", dark, false)
            );
            // High contrast ignores it.
            assert_eq!(
                css_in(true, dark, true, true),
                css_in(false, dark, true, true)
            );
        }
    }

    /// Neutral keeps the text readable: text, dim text and the accent button
    /// on the plain surfaces in light and dark.
    #[test]
    fn the_neutral_shell_keeps_its_contrast() {
        for dark in [false, true] {
            let at = |n: &str| {
                let c = value_in(true, "purple", n, dark, false).unwrap();
                parse(c).0
            };
            for ground in ["dl_window_tint", "dl_panel"] {
                let bg = at(ground);
                for (fg, min) in [
                    ("dl_text", 7.0),
                    ("dl_text_dim", 4.5),
                    ("dl_accent_text", 4.5),
                ] {
                    let r = ratio(at(fg), bg);
                    assert!(r >= min, "{fg} on {ground} dark={dark}: {r:.2}");
                }
            }
        }
    }

    /// Every theme defines every token in light and dark, and its text pairs
    /// hold: text on the grounds 4.5:1, status text on the grounds and their
    /// tints, the glyph on a tile, the text on a solid fill.
    #[test]
    fn every_theme_resolves_every_token_and_keeps_its_contrast() {
        use super::super::accent::{contrast, parse_hex};
        let shell = ["dl_panel", "dl_window_tint", "dl_window_tint_2"];
        for theme in Theme::ALL {
            for dark in [false, true] {
                let at = |m: &str| format!("{} dark={dark}: {m}", theme.id());
                for name in TOKENS.iter().map(|(n, _, _)| *n).chain(shell) {
                    let v = value_th(theme, "system", name, dark, false)
                        .unwrap_or_else(|| panic!("{}", at(name)));
                    assert!(!v.is_empty(), "{}", at(name));
                }
                // Expression values (the classic wash) are measured on their base.
                let hex = |name: &str| -> [f64; 3] {
                    let v = value_th(theme, "system", name, dark, false).unwrap();
                    let v = v
                        .strip_prefix("mix(")
                        .map_or(v, |m| m.split(',').next().unwrap());
                    parse_hex(v)
                };
                let grounds = [
                    "dl_bg",
                    "dl_sidebar",
                    "dl_surface",
                    "dl_surface_2",
                    "dl_panel",
                ];
                for text in ["dl_text", "dl_text_dim", "dl_hint"] {
                    for ground in grounds {
                        let r = contrast(hex(text), hex(ground));
                        assert!(r >= 4.5, "{}", at(&format!("{text} on {ground} {r:.2}")));
                    }
                }
                for status in ["success", "warn", "error", "live"] {
                    let text = hex(&format!("dl_{status}_text"));
                    for ground in [
                        "dl_bg",
                        "dl_surface",
                        "dl_surface_2",
                        &format!("dl_{status}_container"),
                    ] {
                        let r = contrast(text, hex(ground));
                        assert!(
                            r >= 4.5,
                            "{}",
                            at(&format!("{status} text on {ground} {r:.2}"))
                        );
                    }
                }
                for tile in ["blue", "pink", "green", "amber", "purple", "grey"] {
                    let r = contrast(
                        hex(&format!("dl_tint_{tile}_fg")),
                        hex(&format!("dl_tint_{tile}")),
                    );
                    assert!(r >= 4.5, "{}", at(&format!("tile {tile} {r:.2}")));
                }
                for (fg, bg) in [
                    ("dl_on_error", "dl_error_fill"),
                    ("dl_on_fill", "dl_success"),
                    ("dl_on_fill", "dl_warn"),
                    ("dl_on_inverse", "dl_inverse"),
                ] {
                    let r = contrast(hex(fg), hex(bg));
                    assert!(r >= 4.5, "{}", at(&format!("{fg} on {bg} {r:.2}")));
                }
                let r = contrast(hex("dl_outline"), hex("dl_surface"));
                assert!(r >= 3.0, "{}", at(&format!("outline {r:.2}")));
            }
        }
    }

    /// A fresh config is Ink, style System, accent Blue; the old
    /// "match the system look" becomes the System look, an earlier appearance
    /// choice keeps Classic, a stored theme wins.
    #[test]
    fn a_fresh_config_is_mango_and_old_choices_migrate() {
        use super::super::accent;
        let dir = std::env::temp_dir().join(format!("desklink-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(accent::load_theme_from(&dir), Theme::Mango);
        assert_eq!(accent::load_from(&dir), "blue", "accent");
        assert!(!accent::load_match_from(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("appearance"), "dark").unwrap();
        assert_eq!(accent::load_theme_from(&dir), Theme::Classic);
        accent::save_match_to(&dir, true).unwrap();
        assert_eq!(accent::load_theme_from(&dir), Theme::System);
        accent::save_theme_to(&dir, Theme::Neutral).unwrap();
        assert_eq!(accent::load_theme_from(&dir), Theme::Neutral);
        std::fs::write(dir.join("appearance-theme"), "plaid").unwrap();
        assert_eq!(
            accent::load_theme_from(&dir),
            Theme::System,
            "a bad file migrates"
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(theme(), Theme::Mango, "the process default");
    }

    /// The stylesheets name no fixed blue or green for an accent: what the
    /// accent colours reads a token, so a swatch recolours everything.
    #[test]
    fn the_stylesheets_hold_no_fixed_accent_colour() {
        use super::super::accent::{parse_hex, to_oklch};
        for (file, css) in [
            ("style.css", include_str!("../../style.css")),
            ("files-ui.css", include_str!("../../files-ui.css")),
            ("ui-kit.css", include_str!("../../ui-kit.css")),
            ("wave-c.css", include_str!("../../wave-c.css")),
        ] {
            for (at, _) in css.match_indices('#') {
                let hex = &css[at..(at + 7).min(css.len())];
                if hex.len() < 7 || !hex[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
                    continue;
                }
                let (_, chroma, hue) = to_oklch(parse_hex(hex));
                // A saturated blue or green is an accent in disguise.
                assert!(
                    chroma < 0.04 || !(120.0..300.0).contains(&hue),
                    "{file}: fixed colour {hex} (use a token)"
                );
            }
        }
    }
}
