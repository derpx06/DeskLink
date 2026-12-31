/*
 * SPDX-FileCopyrightText: 2024 Albert Vaca Cintora <albertvaka@gmail.com>
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose

import android.content.Context
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.preference.PreferenceManager
import org.desklink.mobile.R
import org.desklink.mobile.ui.ThemeUtil

/**
 * DeskLink's tokens: the design's phone palette (`pl` light, `pd` dark), value for value. Colour
 * has one meaning each: accent = actions, mint = connected, coral = the desk (or another device)
 * is using this one, amber = waiting on you, red = stop or error. The terminal stays dark in both.
 */
/** One hue per feature family. Each is 3:1 or better on [DeskLinkColors.surface] (glyph contrast), never used for text. */
@Immutable
data class FeatureHues(
    val sky: Color,
    val teal: Color,
    val violet: Color,
    val rose: Color,
    val sand: Color,
    val leaf: Color,
)

@Immutable
data class DeskLinkColors(
    val isDark: Boolean,
    /** `w`: the window. */
    val bg: Color,
    /** `c`: cards. */
    val surface: Color,
    /** `s`: key caps, tracks and other recessed secondary surfaces. */
    val surface2: Color,
    /** Layer above [surface]: menus, popups, a card lifted over a card. Tone, not shadow. */
    val raised: Color,
    /** Layer above [raised]: bottom sheets and dialogs. */
    val sheet: Color,
    /** The feature hues: a 24 dp glyph and one soft header wash per screen, never a tile fill. */
    val hue: FeatureHues,
    /** The navigation bar's own surface (M3 "surface container"). */
    val navBar: Color,
    /** `l`: card edges and dividers. */
    val hairline: Color,
    /** `b`: outlines of buttons and sheet handles. */
    val hairlineStrong: Color,
    /** `t`, `t2`: text. */
    val text: Color,
    val textDim: Color,
    /** `t3`: never text (under 4.5:1); offline glyphs and disabled icons only. */
    val textFaint: Color,
    /** `a`, `at`, `ao`: actions, accent text, text on an accent fill. */
    val accent: Color,
    val accentText: Color,
    val onAccent: Color,
    /** `ac`, `aco`: the tonal container (navigation indicator, chips, tonal buttons) and its text. */
    val accentContainer: Color,
    val onAccentContainer: Color,
    /** The stronger container ("Send files") and its text. */
    val primaryContainer: Color,
    val onPrimaryContainer: Color,
    /** `m`: connected and success, and nothing else. */
    val mint: Color,
    /** Mint dark enough to be text (the light `m` is 3.5:1 on a card). */
    val mintText: Color,
    /** `o`, `ot`, `ob`: the desk is using this phone. Always paired with an End. */
    val coral: Color,
    val coralText: Color,
    val coralContainer: Color,
    /** `k`: the faint fill behind icons. */
    val fill: Color,
    /** `sw`: a switch track when off (3:1 or better against the card). */
    val switchOff: Color,
    /** The off switch's outline: the same colour as the track. */
    val switchOutline: Color,
    /** `inv`, `invt`: snackbars and other inverted surfaces. */
    val inverse: Color,
    val onInverse: Color,
    /** `rd`: stop, error, unpair, as text or an icon. */
    val red: Color,
    /** A destructive button's fill (Unpair) and the white on it. */
    val redFill: Color,
    val onRedFill: Color,
    /** Waiting on you: a permission to grant, a pairing to answer. */
    val amber: Color,
    val terminalBg: Color,
    val terminalFg: Color,
    /** Neutral glass: the card, button and chip fill, drawn over the page glow (white 5.5 % dark / 70 % light). High contrast: solid. */
    val glass: Color,
    /** A glass layer above [glass] (white 9 % dark / 90 % light): pressed, selected, the floating bar. */
    val glassStrong: Color,
    /** The page glow: blue from the top left, teal on the right, violet bottom left. All transparent in high contrast. */
    val glow: Color,
    val glowTeal: Color,
    val glowViolet: Color,
    /** Behind modals and sheets. */
    val scrim: Color,
)

val LightTokens = DeskLinkColors(
    isDark = false,
    bg = Color(0xFFF7F5F2),
    // Glass (white 70 %) over the paper, settled to one opaque tone for the places that cannot be see-through.
    surface = Color(0xFFFFFDFB),
    surface2 = Color(0xFFEFECE7),
    raised = Color(0xFFFFFFFF),
    sheet = Color(0xFFFFFFFF),
    hue = FeatureHues(
        sky = Color(0xFF2F6FB0), teal = Color(0xFF11766F), violet = Color(0xFF6C55B4),
        rose = Color(0xFFB0446A), sand = Color(0xFF9A6200), leaf = Color(0xFF3F7A2A),
    ),
    navBar = Color(0xFFF3F0EC),
    hairline = Color(0x17181C28),
    hairlineStrong = Color(0xFF8C867D),
    text = Color(0xFF1C1A17),
    textDim = Color(0xFF55504A),
    textFaint = Color(0xFF6B655C),
    accent = Color(0xFF3B47D1),
    accentText = Color(0xFF3B47D1),
    onAccent = Color(0xFFFFFFFF),
    accentContainer = Color(0xFFE4E6FA),
    onAccentContainer = Color(0xFF1B2270),
    primaryContainer = Color(0xFFDDE1FB),
    onPrimaryContainer = Color(0xFF1B2270),
    mint = Color(0xFF14966A),
    mintText = Color(0xFF17784A),
    coral = Color(0xFFA84300),
    coralText = Color(0xFFA84300),
    coralContainer = Color(0xFFFBE9DC),
    fill = Color(0x0D15181F),
    switchOff = Color(0xFF7D8495),
    switchOutline = Color(0xFF7D8495),
    inverse = Color(0xFF2E3036),
    onInverse = Color(0xFFF0F0F7),
    red = Color(0xFFC93D3D),
    redFill = Color(0xFFB3261E),
    onRedFill = Color(0xFFFFFFFF),
    amber = Color(0xFF8A5700),
    terminalBg = Color(0xFF0E0F11),
    terminalFg = Color(0xFFD9DBE0),
    glass = Color(0xB3FFFFFF),
    glassStrong = Color(0xE6FFFFFF),
    glow = Color(0x426F9BFF),
    glowTeal = Color(0x2950D2BE),
    glowViolet = Color(0x1F8B6CF0),
    scrim = Color(0x52000000),
)

val DarkTokens = DeskLinkColors(
    isDark = true,
    bg = Color(0xFF121110),
    // A step above the page as it is painted (glow and grain lift it to #26272D at the top): darker, a card reads as a hole in the page.
    surface = Color(0xFF302F36),
    surface2 = Color(0xFF393840),
    raised = Color(0xFF35343C),
    sheet = Color(0xFF3B3A42),
    hue = FeatureHues(
        sky = Color(0xFF8FBFF0), teal = Color(0xFF6FD1C6), violet = Color(0xFFB9A6F2),
        rose = Color(0xFFF0A0BD), sand = Color(0xFFE8B866), leaf = Color(0xFFA6D689),
    ),
    navBar = Color(0xFF28272D),
    hairline = Color(0x17FFFFFF),
    hairlineStrong = Color(0xFF8A847C),
    text = Color(0xFFEDEAE5),
    textDim = Color(0xFFB8B2A9),
    textFaint = Color(0xFFA8A298),
    accent = Color(0xFFA9B4FF),
    accentText = Color(0xFFA9B4FF),
    onAccent = Color(0xFF0F1659),
    accentContainer = Color(0xFF262B6B),
    onAccentContainer = Color(0xFFDDE1FF),
    primaryContainer = Color(0xFF30378F),
    onPrimaryContainer = Color(0xFFDDE1FF),
    mint = Color(0xFF5FE0B0),
    mintText = Color(0xFF5FE0B0),
    coral = Color(0xFFFFA348),
    coralText = Color(0xFFFFB87A),
    coralContainer = Color(0xFF3A2A1C),
    fill = Color(0x0FFFFFFF),
    switchOff = Color(0xFF7F879C),
    switchOutline = Color(0xFF7F879C),
    inverse = Color(0xFFE2E2E9),
    onInverse = Color(0xFF2F3036),
    red = Color(0xFFFF8585),
    redFill = Color(0xFFB3261E),
    onRedFill = Color(0xFFFFFFFF),
    amber = Color(0xFFEDB64A),
    terminalBg = Color(0xFF0E0F11),
    terminalFg = Color(0xFFD9DBE0),
    glass = Color(0x0EFFFFFF),
    glassStrong = Color(0x17FFFFFF),
    glow = Color(0x4A6F9BFF),
    glowTeal = Color(0x2950D2BE),
    glowViolet = Color(0x1F8B6CF0),
    scrim = Color(0x99000000),
)

/** The high-contrast looks: pure black / white page, near-full-strength text, strong edges, solid surfaces and no glow. */
val HighContrastDarkTokens = DarkTokens.copy(
    bg = Color(0xFF000000), surface = Color(0xFF0A0A0A), surface2 = Color(0xFF161616), raised = Color(0xFF111111), sheet = Color(0xFF1A1A1A), navBar = Color(0xFF000000),
    hairline = Color(0x8CFFFFFF), hairlineStrong = Color(0xFFBDBDBD),
    text = Color(0xFFFFFFFF), textDim = Color(0xFFECECEC), textFaint = Color(0xFFD6D6D6),
    accent = Color(0xFFA9D0FF), accentText = Color(0xFFA9D0FF), onAccent = Color(0xFF00203F),
    accentContainer = Color(0xFF252E38), onAccentContainer = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFF1A3A66), onPrimaryContainer = Color(0xFFFFFFFF),
    mint = Color(0xFF7DFFB4), mintText = Color(0xFF7DFFB4), coral = Color(0xFFFFB87A), coralText = Color(0xFFFFB87A), coralContainer = Color(0xFF2E1D10),
    switchOff = Color(0xFFBDBDBD), switchOutline = Color(0xFFBDBDBD),
    red = Color(0xFFFFA3A3), redFill = Color(0xFFA30000), amber = Color(0xFFFFD270),
    glass = Color(0xFF0A0A0A), glassStrong = Color(0xFF161616),
    glow = Color.Transparent, glowTeal = Color.Transparent, glowViolet = Color.Transparent, scrim = Color(0xCC000000),
)

val HighContrastLightTokens = LightTokens.copy(
    bg = Color(0xFFFFFFFF), surface = Color(0xFFFFFFFF), surface2 = Color(0xFFF0F0F0), raised = Color(0xFFFFFFFF), sheet = Color(0xFFFFFFFF), navBar = Color(0xFFFFFFFF),
    hairline = Color(0x8C000000), hairlineStrong = Color(0xFF4A4A4A),
    text = Color(0xFF000000), textDim = Color(0xFF1A1A1A), textFaint = Color(0xFF333333),
    accent = Color(0xFF0B3C85), accentText = Color(0xFF0B3C85), onAccent = Color(0xFFFFFFFF),
    accentContainer = Color(0xFFD6E3FF), onAccentContainer = Color(0xFF001233),
    primaryContainer = Color(0xFFD6E3FF), onPrimaryContainer = Color(0xFF001233),
    mint = Color(0xFF00432A), mintText = Color(0xFF00432A), coral = Color(0xFF7A2F00), coralText = Color(0xFF7A2F00), coralContainer = Color(0xFFFBE9DC),
    switchOff = Color(0xFF4A4A4A), switchOutline = Color(0xFF4A4A4A),
    red = Color(0xFF8C0009), redFill = Color(0xFF8C0009), amber = Color(0xFF4D3300),
    glass = Color(0xFFFFFFFF), glassStrong = Color(0xFFF0F0F0),
    glow = Color.Transparent, glowTeal = Color.Transparent, glowViolet = Color.Transparent, scrim = Color(0x99000000),
)

/** A feature's icon colours: the glyph (82 % hue, 18 % text) and its tile (the hue at 11 %). */
@Immutable
data class HueTint(val glyph: Color, val tile: Color)

/** The contract's icon hues (Home shortcuts and the three action buttons). Tinted by [hueTint]; never text. */
object IconHues {
    val clipboard = Color(0xFF4F86F7)
    val link = Color(0xFF19A98C)
    val notes = Color(0xFFE0952B)
    val bucket = Color(0xFF8B6CF0)
    val unlock = Color(0xFF2F9BD6)
    val ring = Color(0xFFE0517A)
    val lock = Color(0xFF3AA05A)
    val more = Color(0xFF8A93A8)
    val sound = Color(0xFFE0703F)
    val computer = clipboard
    val send = link
    val terminals = bucket
}

/** The colour of a settings row's icon tile: the hue of the feature the icon stands for; grey for an icon that stands for none. */
fun iconHue(@androidx.annotation.DrawableRes icon: Int): Color = when (icon) {
    R.drawable.sym_content_paste, R.drawable.sym_person, R.drawable.sym_badge, R.drawable.sym_desktop_windows, R.drawable.sym_devices -> IconHues.clipboard
    R.drawable.sym_add, R.drawable.sym_qr_code_scanner, R.drawable.sym_upload, R.drawable.sym_upload_file, R.drawable.sym_photo_library, R.drawable.sym_public -> IconHues.link
    R.drawable.sym_notifications, R.drawable.sym_notifications_active, R.drawable.sym_info, R.drawable.sym_coffee -> IconHues.notes
    R.drawable.sym_folder_zip, R.drawable.sym_inventory, R.drawable.sym_mouse, R.drawable.sym_touch_app, R.drawable.sym_accessibility_new, R.drawable.sym_music_note, R.drawable.sym_palette -> IconHues.bucket
    R.drawable.sym_restart_alt, R.drawable.sym_refresh, R.drawable.sym_lock_open, R.drawable.sym_dark_mode, R.drawable.sym_swap_vert -> IconHues.unlock
    R.drawable.sym_call, R.drawable.sym_lock, R.drawable.sym_shield, R.drawable.sym_encrypted, R.drawable.sym_fingerprint, R.drawable.sym_check_circle -> IconHues.lock
    R.drawable.sym_volume_up -> IconHues.sound
    R.drawable.sym_vibration, R.drawable.sym_mic -> IconHues.ring
    else -> IconHues.more
}

/** A feature's own colour, the same wherever the feature is shown: a soft tile of it and a glyph moved towards the text colour until it reads. High contrast: a full-strength text glyph. */
fun DeskLinkColors.hueTint(hue: Color): HueTint = when {
    glow == Color.Transparent -> HueTint(text, fill)
    isDark -> HueTint(lerp(hue, Color.White, 0.42f), hue.copy(alpha = 0.24f))
    else -> HueTint(lerp(hue, Color.Black, 0.36f), hue.copy(alpha = 0.16f))
}

/** Colours that stay the same in every theme because they depict a thing (a lit laptop screen, the logo, the image viewer), not a surface. */
object DeskLinkFixed {
    val screenLit = Color(0xFF2B3550)
    val bezel = Color(0xFF2A2A2E)
    val logoBg = Color(0xFF14213D)
    val viewerBg = Color(0xFF0B0B0C)
    /** Text and icons on [viewerBg] and on the dark pills over a document or picture. */
    val viewerFg = Color(0xFFF1F3F8)
    /** The terminal preview and pane (docs/design): ground, text, and the green / blue / dim of a prompt line. */
    val termBg = Color(0xFF06080C)
    val termFg = Color(0xFFC7D0E2)
    val termGreen = Color(0xFF5FE0B0)
    val termBlue = Color(0xFF7AA2FF)
    val termDim = Color(0xFF6B7488)
    /** A file thumbnail's pastel sheets (pink, blue, rose) and its lines: the same in light and dark, as in the design. */
    val sheetA = listOf(Color(0xFFF5D3EC), Color(0xFFCF9CC7))
    val sheetB = listOf(Color(0xFFEEF2FC), Color(0xFFC9D4F2))
    val sheetC = listOf(Color(0xFFFDEAEA), Color(0xFFEFB9B9))
    val sheetInk = Color(0xFF141828)
    /** The document tiles' coloured band (plum, blue, red; top, bottom): fixed art. */
    val bandA = listOf(Color(0xFF9C2F8E), Color(0xFF5A1D63))
    val bandB = listOf(Color(0xFF3B5BB5), Color(0xFF223A7D))
    val bandC = listOf(Color(0xFFD65A5A), Color(0xFF9A2F3B))
    /** The lit top of a dark card's edge: white 22 %. */
    val cardRim = Color(0x38FFFFFF)
    /** The scrim of a pill over a page ("Page 3 of 66"): dark in every theme. */
    val pill = Color(0xD60E1016)
    /** The hairline round it: white 14 %. */
    val pillEdge = Color(0x24FFFFFF)
    /** A PDF page: paper, white in every theme. */
    val paper = Color(0xFFFFFFFF)

    /** The launcher icon's white tile (top, bottom): the mark is drawn for it in every theme. */
    val markTop = Color(0xFFFFFFFF)
    val markBottom = Color(0xFFEDF1FA)

    /** A label laid over a picture or a dark preview (the kind of a document tile). */
    val overPicture = Color(0xFFFFFFFF)
    val overPictureBg = Color(0xB30A0C11)

    /** A destructive word on the white text surfaces of a dialog field (an error under a field). */
    val fieldError = Color(0xFFCC2222)

    /** The camera scan: black behind the picture, white text and hairlines on it. */
    val scanBg = Color(0xFF000000)
}

/**
 * Motion tokens. Every duration is 0 (no travel, no scale) when [LocalReducedMotion] is on; the entrance then is a short fade.
 * Enter 280 ms ease-out with a 6 dp rise and a 40 ms stagger (six items at most), once per visit; exit 160 ms; a press scales to
 * 0.97 on a spring; the tab pill is a spring; colours cross-fade 300 ms; a number tweens 400 ms; the page glow drifts over 14 s.
 */
object DeskLinkMotion {
    /** Press feedback, colour edges. */
    const val FAST = 120

    /** Tab and chip changes, cross-fades. */
    const val BASE = 180

    /** Sheets, progress, anything that travels. */
    const val SLOW = 280

    const val ENTER = 280

    /** A screen or a tab moving in: Material 3 "medium 4"-ish, long enough to read the direction. */
    const val NAV = 300

    /** Material 3 emphasized (decelerate-biased) easing for anything that travels across the screen. */
    val emphasized = androidx.compose.animation.core.CubicBezierEasing(0.2f, 0f, 0f, 1f)
    const val EXIT = 160
    const val STAGGER = 40
    const val STAGGER_MAX = 6
    const val CROSSFADE = 300
    const val NUMBER = 400

    /** What a reduced-motion entrance does instead: a fade this long, no rise. */
    const val REDUCED_FADE = 90

    /** How far an entering item rises. */
    val RISE = 6.dp

    const val PRESS_SCALE = 0.97f

    /** Ease-out: starts fast, settles slowly. */
    val easeOut = androidx.compose.animation.core.CubicBezierEasing(0.16f, 1f, 0.3f, 1f)

    /** The start delay of item [index] in a staggered entrance: 40 ms each, the seventh and later with the sixth. */
    fun staggerDelay(index: Int) = index.coerceIn(0, STAGGER_MAX - 1) * STAGGER

    /** Duration for [ms], or 0 when [reduced]. */
    fun ms(ms: Int, reduced: Boolean) = if (reduced) 0 else ms

    /** A press: quick, barely any overshoot. */
    fun <T> press(): androidx.compose.animation.core.SpringSpec<T> =
        androidx.compose.animation.core.spring(dampingRatio = 0.7f, stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow * 2)

    /** A list item or a card settling into its new place. */
    fun <T> place(): androidx.compose.animation.core.SpringSpec<T> =
        androidx.compose.animation.core.spring(dampingRatio = 0.85f, stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow)

    /** The tab pill sliding to the next tab: a touch of overshoot. */
    fun <T> pill(): androidx.compose.animation.core.SpringSpec<T> =
        androidx.compose.animation.core.spring(dampingRatio = 0.72f, stiffness = androidx.compose.animation.core.Spring.StiffnessMedium)
}

/**
 * Whether motion is reduced: the system's animator scale is 0 ("Remove animations") or the app's own setting
 * ([REDUCE_MOTION_KEY]) is on. Provided by the theme; a test or a preview can provide its own.
 */
val LocalReducedMotion = staticCompositionLocalOf { false }

/** animateItem that also keeps still under the app's own "reduce motion" (by itself it only follows Android's animator scale). */
@Composable
fun androidx.compose.foundation.lazy.LazyItemScope.itemMotion(): Modifier = if (LocalReducedMotion.current) Modifier else Modifier.animateItem()

/** The app's own "reduce motion" switch (Settings > Appearance), for phones whose system setting is not reachable. */
const val REDUCE_MOTION_KEY = "reduce_motion"

fun reducedMotionSetting(context: Context): Boolean =
    runCatching {
        android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f ||
            PreferenceManager.getDefaultSharedPreferences(context).getBoolean(REDUCE_MOTION_KEY, false)
    }.getOrDefault(false)

/** Every palette, so the contrast tests walk them all. */
val AllTokens = listOf(LightTokens, DarkTokens, HighContrastLightTokens, HighContrastDarkTokens)

val LocalDeskLinkColors = staticCompositionLocalOf { LightTokens }

/** The tokens of the current theme. */
val tokens: DeskLinkColors
    @Composable get() = LocalDeskLinkColors.current

private fun schemeOf(t: DeskLinkColors): ColorScheme {
    val base = if (t.isDark) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = t.accent, onPrimary = t.onAccent, primaryContainer = t.primaryContainer, onPrimaryContainer = t.onPrimaryContainer,
        secondary = t.textDim, onSecondary = t.bg, secondaryContainer = t.accentContainer, onSecondaryContainer = t.onAccentContainer,
        tertiary = t.mint, onTertiary = t.bg, tertiaryContainer = t.mint.copy(alpha = 0.16f).compositeOver(t.surface), onTertiaryContainer = t.mintText,
        error = t.red, onError = t.bg, errorContainer = t.red.copy(alpha = 0.12f).compositeOver(t.surface), onErrorContainer = t.red,
        background = t.bg, onBackground = t.text, surface = t.bg, onSurface = t.text,
        surfaceVariant = t.surface2, onSurfaceVariant = t.textDim, outline = t.hairlineStrong, outlineVariant = t.hairline.compositeOver(t.bg),
        inverseSurface = t.inverse, inverseOnSurface = t.onInverse, inversePrimary = (if (t.isDark) LightTokens else DarkTokens).accent,
        surfaceTint = Color.Transparent, scrim = Color.Black,
        surfaceBright = t.surface, surfaceDim = t.bg, surfaceContainerLowest = t.surface,
        surfaceContainerLow = t.surface, surfaceContainer = t.navBar, surfaceContainerHigh = t.surface2,
        surfaceContainerHighest = t.surface2,
    )
}

/** JetBrains Mono (OFL-1.1, bundled) for anything technical: paths, codes, sizes, terminal text. */
val MonoFamily = FontFamily(
    Font(R.font.geist_mono_regular, FontWeight.Normal),
    Font(R.font.geist_mono_medium, FontWeight.Medium),
    Font(R.font.geist_mono_medium, FontWeight.Bold),
)

/** Instrument Serif (OFL-1.1, bundled): the big names and titles only, regular and italic. */
val SerifFamily = FontFamily(
    Font(R.font.instrument_serif_regular, FontWeight.Normal),
    Font(R.font.instrument_serif_regular, FontWeight.Medium),
    Font(R.font.instrument_serif_regular, FontWeight.SemiBold),
    Font(R.font.instrument_serif_italic, FontWeight.Normal, androidx.compose.ui.text.font.FontStyle.Italic),
    Font(R.font.instrument_serif_italic, FontWeight.Medium, androidx.compose.ui.text.font.FontStyle.Italic),
    Font(R.font.instrument_serif_italic, FontWeight.SemiBold, androidx.compose.ui.text.font.FontStyle.Italic),
)

/** Inter (OFL-1.1, bundled): the UI font. Light for the big Home name only comes from [FontWeight.Light], which Inter's regular cut stands in for. */
val InterFamily = FontFamily(
    Font(R.font.geist_regular, FontWeight.Light),
    Font(R.font.geist_regular, FontWeight.Normal),
    Font(R.font.geist_medium, FontWeight.Medium),
    Font(R.font.geist_semibold, FontWeight.SemiBold),
    Font(R.font.geist_semibold, FontWeight.Bold),
)

/** Every text size of the app, by use. Screens say `style = DeskLinkType.x`, never a bare sp. Sizes: 62 / 46 / 32 / 28 / 22 / 17 / 16 / 15 / 14 / 13 / 12 / 11. */
object DeskLinkType {
    /** Whether big titles are set in the serif ("Serif titles" in Appearance); read when the theme is built, so a change takes a recreate. */
    @Volatile var serifTitles: Boolean = true

    private fun serifOr(sans: TextStyle, size: Float, line: Float, tracking: Double): TextStyle =
        if (serifTitles) TextStyle(fontFamily = SerifFamily, fontSize = size.sp, lineHeight = line.sp, fontWeight = FontWeight.Normal, letterSpacing = tracking.sp) else sans

    private fun inter(size: Int, line: Int, weight: FontWeight, tracking: Double = 0.0) =
        TextStyle(fontFamily = InterFamily, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, letterSpacing = tracking.sp)

    /** The same with half sizes (the design has 11.5, 12.5, 14.5). */
    private fun interF(size: Float, line: Float, weight: FontWeight, tracking: Double = 0.0) =
        TextStyle(fontFamily = InterFamily, fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, letterSpacing = tracking.sp)

    /** The computer's name on Home, the one serif line: Instrument Serif 57 (its suffix is set italic in the accent). Tablet: [homeNameWide], 72. */
    val homeName = TextStyle(fontFamily = SerifFamily, fontSize = 57.sp, lineHeight = 58.sp, fontWeight = FontWeight.Normal, letterSpacing = (-1.6).sp)
    val homeNameBold = homeName

    /** The headline of a state card on Home ("Can't reach X."): the serif at 30 / 33. */
    val stateSerif = TextStyle(fontFamily = SerifFamily, fontSize = 30.sp, lineHeight = 33.sp, fontWeight = FontWeight.Normal, letterSpacing = (-0.4).sp)
    val homeNameWide = TextStyle(fontFamily = SerifFamily, fontSize = 72.sp, lineHeight = 74.sp, fontWeight = FontWeight.Normal, letterSpacing = (-2.0).sp)
    val homeNameWideBold = homeNameWide

    /** The device name where 46 would not fit (a header on a detail page): 32/700, tight. */
    val hero = inter(32, 38, FontWeight.Bold, -0.5)

    /** A tab's big title ("Files", "Notes"): 28 semibold. */
    /** A page's one big line (Ring, an ask, About): serif 48 / 50 with the serif switch on, else the bold 32. */
    val displaySerif get() = serifOr(inter(32, 38, FontWeight.Bold, -0.5), 48f, 50f, -1.2)

    val screenTitle get() = serifOr(inter(28, 34, FontWeight.SemiBold, -0.7), 36f, 40f, -0.8)

    /** The greeting on the splash: 26/32. */
    val splash = inter(26, 32, FontWeight.SemiBold, -0.6)

    /** The greeting on Home ("Good morning"): 15 semibold, -0.015em; "Welcome back" under it is [greetingSub] (11.5). */
    val greeting = interF(15f, 18f, FontWeight.SemiBold, -0.225)
    val greetingSub = interF(11.5f, 15f, FontWeight.Medium)

    /** Home's connection line: the status word 12/600 (+0.01em) and what follows it 12/500. */
    val statusWord = interF(12f, 17f, FontWeight.SemiBold, 0.12)
    val statusRest = interF(12f, 17f, FontWeight.Medium)

    /** A micro-label in mono: 11 / 16, wide tracking (the mockups' CONNECTED · WI-FI · 12 MS, dates). Case is the caller's. */
    val monoLabel = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 16.sp, fontWeight = FontWeight.Normal, letterSpacing = 0.8.sp)

    /** The three Home buttons' label 12/600; a shortcut's label 12/500; a section action 12/600. */
    val actionLabel = interF(12f, 14.4f, FontWeight.SemiBold)
    val shortcutLabel = interF(12f, 15f, FontWeight.Medium)
    val sectionAction = interF(12f, 16f, FontWeight.SemiBold)


    /** The Now Playing chip: title 13/600, artist 11.5/400. */
    val chipTitle = interF(13f, 16.25f, FontWeight.SemiBold)
    val chipArtist = interF(11.5f, 15f, FontWeight.Normal)

    /** A "Just arrived" tile: name 12.5/600, size 11/500, the kind badge 9/800 (+0.04em). */
    val tileName = interF(12.5f, 15.6f, FontWeight.SemiBold, -0.125)
    val tileMeta = interF(11f, 15f, FontWeight.Medium)
    val badge = interF(9f, 12f, FontWeight.ExtraBold, 0.36)

    /** Now Playing: the title 24/700 (30 on a tablet), the artist 13/500, the times 11/600 and the top label 12.5/600. */
    val npTitle = interF(24f, 28f, FontWeight.Bold, -0.6)
    val npTitleWide = interF(30f, 34f, FontWeight.Bold, -0.75)
    val npArtist = interF(13f, 18f, FontWeight.Medium)
    val npTime = interF(11f, 14f, FontWeight.SemiBold).merge(TextStyle(fontFeatureSettings = "tnum"))
    val npLabel = interF(12.5f, 16f, FontWeight.SemiBold)

    /** A terminal block's title 14.5/700 and its size line 11.5/500. */
    val blockTitle = interF(14.5f, 20f, FontWeight.Bold, -0.145)
    val blockMeta = interF(11.5f, 15f, FontWeight.Medium)

    /** Section headers ("Shortcuts"): 15 semibold. */
    val section = inter(15, 20, FontWeight.SemiBold)

    /** A row's title (16/500) and its summary line (14/400). */
    val rowTitle = inter(16, 22, FontWeight.Medium)
    val rowSummary = inter(14, 20, FontWeight.Normal)

    /** A card's or a group's title: 16/600. */
    val cardTitle = inter(16, 22, FontWeight.SemiBold, -0.1)

    /** Empty and error states: 17/600. */
    val stateTitle = inter(17, 22, FontWeight.SemiBold)

    /** Body copy: 14/400. */
    val body = inter(14, 20, FontWeight.Normal)

    /** A button's or tile's label: 13/500. */
    val label = inter(13, 18, FontWeight.Medium)

    /** Meta lines (status, sizes, dates): 13/400 and the small 12/400. */
    val meta = inter(13, 18, FontWeight.Normal)
    val metaSmall = inter(12, 16, FontWeight.Normal)

    /** Tab-bar labels and chips' words: 11/500 (never below 11). */
    val micro = inter(11, 14, FontWeight.Medium)

    /** Lead copy under a headline (onboarding, pairing): 15/22 and 16/24. */
    val lead = inter(15, 22, FontWeight.Normal)
    val lede = inter(16, 24, FontWeight.Normal)

    /** A page's headline on first-run and pairing screens: 32/38 semibold, tight. */
    val display = inter(32, 38, FontWeight.SemiBold, -0.8)

    /** A sheet's title (24/30) and a dialog's (20/26), both semibold. */
    val sheetTitle get() = serifOr(inter(24, 30, FontWeight.SemiBold, -0.3), 32f, 36f, -0.6)
    val dialogTitle = inter(22, 28, FontWeight.SemiBold, -0.2)

    /** The scan screen's bar title: 18/24 medium. */
    val barTitle = inter(18, 24, FontWeight.Medium)

    /** The pairing code's groups: 42 mono semibold, spaced. */
    val code = TextStyle(fontFamily = MonoFamily, fontSize = 42.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 4.sp)

    /** Digits of equal width, for times, sizes, percentages and counters that change in place. */
    val tabular = TextStyle(fontFeatureSettings = "tnum")

    /** Technical text: "Local network · 12 ms · 82%", "120×40". */
    val mono = TextStyle(fontFamily = MonoFamily, fontSize = 12.sp, lineHeight = 16.sp, fontFeatureSettings = "tnum")

    // The content screens' exact sizes (docs/design/PARITY-content.md): 1 CSS px = 1 dp / 1 sp, em letter-spacing x size.
    /** Under a tab's title: 13/500. */
    val tabSub = inter(13, 20, FontWeight.Medium)
    /** A list row's title (14.5/650, -0.01em) and its meta (12/500). */
    val itemTitle = TextStyle(fontFamily = InterFamily, fontSize = 14.5.sp, lineHeight = 21.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.145).sp)
    val itemMeta = inter(12, 18, FontWeight.Medium)
    /** "Today", "Earlier": 12/600 faint. */
    val group = inter(12, 18, FontWeight.SemiBold)
    /** A filter chip: 12.5/600. */
    val chip = TextStyle(fontFamily = InterFamily, fontSize = 12.5.sp, lineHeight = 19.sp, fontWeight = FontWeight.SemiBold)
    /** A detail pane's title (20/700, -0.02em) and its meta (12.5/500). */
    val paneTitle = inter(20, 24, FontWeight.Bold, -0.4)
    val paneMeta = TextStyle(fontFamily = InterFamily, fontSize = 12.5.sp, lineHeight = 19.sp, fontWeight = FontWeight.Medium)
    /** A pane button (13/700), the page pill (11.5/700), a terminal key (12/600). */
    val paneButton = inter(13, 19, FontWeight.Bold)
    val pagePill = TextStyle(fontFamily = InterFamily, fontSize = 11.5.sp, lineHeight = 17.sp, fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum")
    val key = inter(12, 18, FontWeight.SemiBold)
    /** A note open in its pane: body 14/1.7, title 22/700 -0.02em. */
    val editorBody = inter(14, 24, FontWeight.Normal)
    val editorTitle = inter(22, 26, FontWeight.Bold, -0.44)
    /** The block editor's headings: 28 / 22 / 18 semibold. */
    val editorH1 = inter(28, 36, FontWeight.SemiBold, -0.4)
    val editorH2 = inter(22, 30, FontWeight.SemiBold, -0.2)
    val editorH3 = inter(18, 26, FontWeight.SemiBold)
    /** A block's text in the editor: 16/24. */
    val editorText = inter(16, 24, FontWeight.Normal)
    val editorCode = TextStyle(fontFamily = MonoFamily, fontSize = 14.sp, lineHeight = 22.sp)
    /** A terminal card's name (14.5/700, -0.01em) and meta (11.5/500). */
    val cardName = TextStyle(fontFamily = InterFamily, fontSize = 14.5.sp, lineHeight = 21.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.145).sp)
    val cardMeta = TextStyle(fontFamily = InterFamily, fontSize = 11.5.sp, lineHeight = 17.sp, fontWeight = FontWeight.Medium)
    /** Terminal preview 11/1.65 mono, the open pane 12/1.65. */
    val monoPreview = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 18.sp)
    val monoPane = TextStyle(fontFamily = MonoFamily, fontSize = 12.sp, lineHeight = 20.sp)

    /** Terminal previews: 11sp mono. */
    val monoSmall = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 15.sp)

    /** The Home terminal block: 11 mono on 18.15. */
    val monoBlock = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 18.15.sp)
}

/** [style] with tabular numerals (a ticking time or size must not jiggle). */
fun TextStyle.tabular(): TextStyle = copy(fontFeatureSettings = "tnum")

/** The 4-point spacing scale and the few fixed layout numbers every screen shares. */
object DeskLinkSpacing {
    val xs = 4.dp
    val sm = 8.dp
    val md = 12.dp
    val lg = 16.dp
    val xl = 24.dp
    val xxl = 32.dp
    val huge = 48.dp

    /** Left and right margin of a screen. */
    val page = 16.dp

    /** Gap between cards and between the rows of a group (the window shows through 2 dp). */
    val cardGap = 12.dp

    /** Smallest touch target. */
    val touch = 48.dp
}

/** The design's corner radii by use. Material's own slots are mapped from the same numbers in [DeskLinkShapes]. */
object DeskLinkShape {
    /** Buttons: the stadium. */
    val stadium: Shape = RoundedCornerShape(50)

    /** Icon squares, fields, snackbars. */
    val small: Shape = RoundedCornerShape(12.dp)

    /** Action tiles on a hero card (M3: 16 for containers and tiles, 12 for fields, 28 for sheets and the search bar). */
    val tile: Shape = RoundedCornerShape(16.dp)

    /** Action tiles on the page, cards of a grid. */
    val card: Shape = RoundedCornerShape(16.dp)

    /** Banners and live strips. */
    val banner: Shape = RoundedCornerShape(20.dp)

    /** Row groups and big cards. */
    val group: Shape = RoundedCornerShape(24.dp)

    /** The hero card. */
    val hero: Shape = RoundedCornerShape(28.dp)

    /** A bottom sheet's top corners. */
    val sheet: Shape = RoundedCornerShape(topStart = 32.dp, topEnd = 32.dp)
}

private val DeskLinkShapes = Shapes(
    extraSmall = RoundedCornerShape(14.dp), // menus: the same 14 dp as the glass field
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/** The Material 3 scale on the design's sizes, so a plain `Text` with a style looks like the design. */
internal val DeskLinkTypography = Typography().run {
    copy(
        displayLarge = DeskLinkType.hero,
        displayMedium = DeskLinkType.screenTitle,
        displaySmall = DeskLinkType.splash,
        headlineLarge = DeskLinkType.screenTitle,
        headlineMedium = DeskLinkType.splash,
        headlineSmall = headlineSmall.copy(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold),
        titleLarge = titleLarge.copy(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold),
        titleMedium = titleMedium.copy(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium),
        titleSmall = titleSmall.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
        bodyLarge = bodyLarge.copy(fontSize = 16.sp, lineHeight = 24.sp, fontWeight = FontWeight.Normal),
        bodyMedium = bodyMedium.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Normal),
        bodySmall = bodySmall.copy(fontSize = 13.sp, lineHeight = 18.sp),
        labelLarge = labelLarge.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
        labelMedium = labelMedium.copy(fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium),
        labelSmall = labelSmall.copy(fontSize = 11.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium),
    ).withInter()
}

/**
 * The app's own typeface on every slot Material still fills itself. Its defaults name "sans-serif" (they are never null) and are
 * tracked out for Roboto: a plain `Text` with no style (a search hint, a tab, a menu) read as another app's.
 */
internal fun Typography.withInter(): Typography {
    fun TextStyle.i() = if (fontFamily == null || fontFamily == androidx.compose.ui.text.font.FontFamily.SansSerif) copy(fontFamily = InterFamily, letterSpacing = 0.sp) else this
    return copy(
        displayLarge = displayLarge.i(), displayMedium = displayMedium.i(), displaySmall = displaySmall.i(),
        headlineLarge = headlineLarge.i(), headlineMedium = headlineMedium.i(), headlineSmall = headlineSmall.i(),
        titleLarge = titleLarge.i(), titleMedium = titleMedium.i(), titleSmall = titleSmall.i(),
        bodyLarge = bodyLarge.i(), bodyMedium = bodyMedium.i(), bodySmall = bodySmall.i(),
        labelLarge = labelLarge.i(), labelMedium = labelMedium.i(), labelSmall = labelSmall.i(),
    )
}

/** Whether "Match wallpaper colours" is on and the phone can (Android 12+). */
fun dynamicColorsActive(context: Context): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
        PreferenceManager.getDefaultSharedPreferences(context).getBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, false)

/** The Material scheme for [dark]: the wallpaper's when it is on, else DeskLink's tokens with the chosen accent. */
fun deskLinkColorScheme(context: Context, dark: Boolean, accent: AccentPalette = AccentChoice.get(context).palette): ColorScheme = when {
    dynamicColorsActive(context) && dark -> dynamicDarkColorScheme(context)
    dynamicColorsActive(context) -> dynamicLightColorScheme(context)
    else -> schemeOf((if (dark) DarkTokens else LightTokens).withAccent(accent))
}

@Composable
fun DeskLinkTheme(context: Context, content: @Composable () -> Unit) = DeskLinkAccentTheme(context, isSystemInDarkTheme(), null, content)

/** The theme with the light or dark palette chosen by the caller (the screenshot harness, previews). */
@Composable
fun DeskLinkFixedTheme(context: Context, dark: Boolean, content: @Composable () -> Unit) = DeskLinkAccentTheme(context, dark, null, content)

/** Light or dark with an explicit [accent] (null = the stored choice, or the wallpaper's when that is on). */
@Composable
fun DeskLinkAccentTheme(context: Context, dark: Boolean, accent: AccentTheme?, content: @Composable () -> Unit) {
    val stored = rememberAccentChoice(context).palette
    DeskLinkType.serifTitles = SerifTitles.get(context)
    val base = if (dark) DarkTokens else LightTokens
    val dynamic = accent == null && dynamicColorsActive(context)
    val scheme = if (dynamic) deskLinkColorScheme(context, dark) else null
    val background = rememberBackgroundChoice(context)
    val target = if (scheme != null) base.withDynamic(scheme) else base.withAccent(accent?.palette ?: stored).withBackground(background)
    DeskLinkMaterialTheme(target, scheme, content)
}

/** The theme on an explicit palette (the accent boards, previews of a variant). */
@Composable
fun DeskLinkPaletteTheme(colors: DeskLinkColors, content: @Composable () -> Unit) =
    DeskLinkMaterialTheme(colors, null, content, animate = false)

/** The always-dark scheme of the remote screen, whatever the phone's theme. */
@Composable
fun DeskLinkDarkTheme(context: Context, content: @Composable () -> Unit) = DeskLinkAccentTheme(context, true, null, content)

/**
 * Also sets the content color: text placed straight on a screen, outside any Surface, would
 * otherwise default to black, unreadable on a dark background. A changed accent cross-fades (colours 600 ms, glow 800 ms),
 * and does not animate under reduced motion.
 */
@Composable
internal fun DeskLinkMaterialTheme(target: DeskLinkColors, dynamic: ColorScheme?, content: @Composable () -> Unit, animate: Boolean = true) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val reduced = androidx.compose.runtime.remember(context) { reducedMotionSetting(context) }
    val colors = if (animate) animatedAccent(target, reduced) else target
    val scheme = dynamic ?: schemeOf(colors)
    MaterialTheme(colorScheme = scheme, typography = DeskLinkTypography, shapes = DeskLinkShapes) {
        CompositionLocalProvider(
            LocalDeskLinkColors provides colors,
            LocalReducedMotion provides reduced,
            LocalContentColor provides scheme.onSurface,
            content = content,
        )
    }
}

@Composable
private fun animatedAccent(t: DeskLinkColors, reduced: Boolean): DeskLinkColors {
    fun spec(ms: Int) = androidx.compose.animation.core.tween<Color>(if (reduced) 0 else ms)
    @Composable fun c(v: Color, ms: Int = 600) = androidx.compose.animation.animateColorAsState(v, spec(ms), label = "accent").value
    return t.copy(
        accent = c(t.accent), accentText = c(t.accentText), onAccent = c(t.onAccent),
        accentContainer = c(t.accentContainer), onAccentContainer = c(t.onAccentContainer),
        primaryContainer = c(t.primaryContainer), onPrimaryContainer = c(t.onPrimaryContainer),
        glow = c(t.glow, 800),
    )
}
