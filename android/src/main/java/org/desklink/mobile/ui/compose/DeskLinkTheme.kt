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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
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
)

val LightTokens = DeskLinkColors(
    isDark = false,
    bg = Color(0xFFF4F1EC),
    surface = Color(0xFFFBFAF7),
    surface2 = Color(0xFFEAE6DF),
    raised = Color(0xFFFFFFFF),
    sheet = Color(0xFFFFFFFF),
    hue = FeatureHues(
        sky = Color(0xFF2F6FB0), teal = Color(0xFF11766F), violet = Color(0xFF6C55B4),
        rose = Color(0xFFB0446A), sand = Color(0xFF9A6200), leaf = Color(0xFF3F7A2A),
    ),
    navBar = Color(0xFFEFEBE4),
    hairline = Color(0x1A000000),
    hairlineStrong = Color(0xFF7A766E),
    text = Color(0xFF1C1B19),
    textDim = Color(0xFF4B4943),
    textFaint = Color(0xFF5F5C55),
    accent = Color(0xFF415F91),
    accentText = Color(0xFF415F91),
    onAccent = Color(0xFFFFFFFF),
    accentContainer = Color(0xFFDBE2F9),
    onAccentContainer = Color(0xFF131C2C),
    primaryContainer = Color(0xFFD6E3FF),
    onPrimaryContainer = Color(0xFF001B3E),
    mint = Color(0xFF006C44),
    mintText = Color(0xFF006C44),
    coral = Color(0xFFA84300),
    coralText = Color(0xFFA84300),
    coralContainer = Color(0xFFFBE9DC),
    fill = Color(0x0D000000),
    switchOff = Color(0xFF7A766E),
    switchOutline = Color(0xFF7A766E),
    inverse = Color(0xFF2E3036),
    onInverse = Color(0xFFF0F0F7),
    red = Color(0xFFBA1A1A),
    redFill = Color(0xFFB3261E),
    onRedFill = Color(0xFFFFFFFF),
    amber = Color(0xFF7A5900),
    terminalBg = Color(0xFF0E0F11),
    terminalFg = Color(0xFFD9DBE0),
)

val DarkTokens = DeskLinkColors(
    isDark = true,
    bg = Color(0xFF0F1013),
    surface = Color(0xFF17181C),
    surface2 = Color(0xFF2A2C32),
    raised = Color(0xFF1F2126),
    sheet = Color(0xFF26282E),
    hue = FeatureHues(
        sky = Color(0xFF8FBFF0), teal = Color(0xFF6FD1C6), violet = Color(0xFFB9A6F2),
        rose = Color(0xFFF0A0BD), sand = Color(0xFFE8B866), leaf = Color(0xFFA6D689),
    ),
    navBar = Color(0xFF1B1C21),
    hairline = Color(0x17FFFFFF),
    hairlineStrong = Color(0xFF74777F),
    text = Color(0xFFE2E2E9),
    textDim = Color(0xFFC4C6D0),
    textFaint = Color(0xFFA3A6B1),
    accent = Color(0xFFAAC7FF),
    accentText = Color(0xFFAAC7FF),
    onAccent = Color(0xFF0A305F),
    accentContainer = Color(0xFF3E4759),
    onAccentContainer = Color(0xFFDAE2F9),
    primaryContainer = Color(0xFF284777),
    onPrimaryContainer = Color(0xFFD6E3FF),
    mint = Color(0xFF6FDC9A),
    mintText = Color(0xFF6FDC9A),
    coral = Color(0xFFFFA348),
    coralText = Color(0xFFFFB87A),
    coralContainer = Color(0xFF3A2A1C),
    fill = Color(0x0FFFFFFF),
    switchOff = Color(0xFF74777F),
    switchOutline = Color(0xFF74777F),
    inverse = Color(0xFFE2E2E9),
    onInverse = Color(0xFF2F3036),
    red = Color(0xFFFFB4AB),
    redFill = Color(0xFFB3261E),
    onRedFill = Color(0xFFFFFFFF),
    amber = Color(0xFFF2C15A),
    terminalBg = Color(0xFF0E0F11),
    terminalFg = Color(0xFFD9DBE0),
)

/** The high-contrast looks: pure black / white page, near-full-strength text, strong edges (the computer's HC table, phone shapes). */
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
)

/** Colours that stay the same in every theme because they depict a thing (a lit laptop screen, the logo, the image viewer), not a surface. */
object DeskLinkFixed {
    val screenLit = Color(0xFF2B3550)
    val bezel = Color(0xFF2A2A2E)
    val logoBg = Color(0xFF14213D)
    val viewerBg = Color(0xFF0B0B0C)
}

/** Motion: three durations and two springs, every one skipped (0 ms, no scale) when "Remove animations" is on. */
object DeskLinkMotion {
    /** Press feedback, colour edges. */
    const val FAST = 120

    /** Tab and chip changes, cross-fades. */
    const val BASE = 180

    /** Sheets, progress, anything that travels. */
    const val SLOW = 280

    /** Duration for [ms], or 0 when [reduced]. */
    fun ms(ms: Int, reduced: Boolean) = if (reduced) 0 else ms

    /** A press: quick, barely any overshoot. */
    fun <T> press(): androidx.compose.animation.core.SpringSpec<T> =
        androidx.compose.animation.core.spring(dampingRatio = 0.7f, stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow * 2)

    /** A list item or a card settling into its new place. */
    fun <T> place(): androidx.compose.animation.core.SpringSpec<T> =
        androidx.compose.animation.core.spring(dampingRatio = 0.85f, stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow)
}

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
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
)

/** The few styles the system type scale lacks. Sizes are the design's: 32 / 30 / 26 / 22 / 18 / 17 / 16 / 15 / 14 / 13 / 12 / 11. */
object DeskLinkType {
    /** The device name in the hero: 32/700, tight. */
    val hero = TextStyle(fontSize = 32.sp, lineHeight = 38.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp)

    /** A tab's big title ("Files", "Notes"): 30/36 with the design's -0.8 tracking. */
    val screenTitle = TextStyle(fontSize = 30.sp, lineHeight = 36.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.8).sp)

    /** The greeting on Home and the splash: 26/32. */
    val splash = TextStyle(fontSize = 26.sp, lineHeight = 32.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.6).sp)

    /** Section headers: 14/500 in the accent colour, sentence case, 16 dp inset. */
    val section = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)

    /** A row's title (16/500) and its summary line (14/400): the Pixel settings pair. */
    val rowTitle = TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium)
    val rowSummary = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Normal)

    /** A card's or a group's title ("Quick actions"): 16/600. */
    val cardTitle = TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.1).sp)

    /** Empty and error states: 17/600. */
    val stateTitle = TextStyle(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold)

    /** Digits of equal width, for times, sizes, percentages and counters that change in place. */
    val tabular = TextStyle(fontFeatureSettings = "tnum")

    /** Technical text: "Local network · 12 ms · 82%", "120×40". */
    val mono = TextStyle(fontFamily = MonoFamily, fontSize = 12.sp, lineHeight = 16.sp, fontFeatureSettings = "tnum")

    /** Terminal previews: 11sp mono. */
    val monoSmall = TextStyle(fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 15.sp)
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
    val rowGap = 2.dp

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
    val banner: Shape = RoundedCornerShape(16.dp)

    /** Row groups and big cards. */
    val group: Shape = RoundedCornerShape(16.dp)

    /** The hero card. */
    val hero: Shape = RoundedCornerShape(28.dp)

    /** A bottom sheet's top corners. */
    val sheet: Shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
}

private val DeskLinkShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/** The Material 3 scale on the design's sizes, so a plain `Text` with a style looks like the design. */
private val DeskLinkTypography = Typography().run {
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
    )
}

/** DeskLink's own palette unless the person turned on wallpaper colors (Android 12+). */
fun deskLinkColorScheme(context: Context, dark: Boolean): ColorScheme {
    val dynamic = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
        PreferenceManager.getDefaultSharedPreferences(context).getBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, false)
    return when {
        dynamic && dark -> dynamicDarkColorScheme(context)
        dynamic -> dynamicLightColorScheme(context)
        else -> schemeOf(if (dark) DarkTokens else LightTokens)
    }
}

@Composable
fun DeskLinkTheme(context: Context, content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    DeskLinkMaterialTheme(deskLinkColorScheme(context, dark), if (dark) DarkTokens else LightTokens, content)
}

/** The theme with the light or dark palette chosen by the caller (the screenshot harness, previews). */
@Composable
fun DeskLinkFixedTheme(context: Context, dark: Boolean, content: @Composable () -> Unit) =
    DeskLinkMaterialTheme(deskLinkColorScheme(context, dark), if (dark) DarkTokens else LightTokens, content)

/** The theme on an explicit palette (the accent boards, previews of a variant). */
@Composable
fun DeskLinkPaletteTheme(colors: DeskLinkColors, content: @Composable () -> Unit) =
    DeskLinkMaterialTheme(schemeOf(colors), colors, content)

/** The always-dark scheme of the remote screen, whatever the phone's theme. */
@Composable
fun DeskLinkDarkTheme(context: Context, content: @Composable () -> Unit) =
    DeskLinkMaterialTheme(deskLinkColorScheme(context, dark = true), DarkTokens, content)

/**
 * Also sets the content color: text placed straight on a screen, outside any Surface, would
 * otherwise default to black, unreadable on a dark background.
 */
@Composable
private fun DeskLinkMaterialTheme(scheme: ColorScheme, colors: DeskLinkColors, content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, typography = DeskLinkTypography, shapes = DeskLinkShapes) {
        CompositionLocalProvider(
            LocalDeskLinkColors provides colors,
            LocalContentColor provides scheme.onSurface,
            content = content,
        )
    }
}
