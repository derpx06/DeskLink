/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.preference.PreferenceManager

/**
 * The accent colour the person picked (Settings > Appearance). Dark and light values are the design's `ACC` table:
 * [dark]/[darkText] on ink, [light]/[lightText] on paper, with the glow's colour per theme.
 */
enum class AccentTheme(val key: String, val dark: Color, val darkText: Color, val light: Color, val lightText: Color, val glowDark: Color, val glowLight: Color) {
    BLUE("blue", Color(0xFFA9B4FF), Color(0xFFB8C1FF), Color(0xFF3B47D1), Color(0xFF3B47D1), Color(0x40A9B4FF), Color(0x2E3B47D1)),
    TEAL("teal", Color(0xFF6FD6C4), Color(0xFF8FE3D3), Color(0xFF0F6B5E), Color(0xFF0F6B5E), Color(0x406FD6C4), Color(0x2E0F6B5E)),
    VIOLET("violet", Color(0xFFA58BFF), Color(0xFFBBA8FF), Color(0xFF6A46E0), Color(0xFF7A5AF0), Color(0x57A58BFF), Color(0x426A46E0)),
    ROSE("rose", Color(0xFFFF7A9C), Color(0xFFFF9AB5), Color(0xFFC93A65), Color(0xFFE0517A), Color(0x52FF7A9C), Color(0x3DC93A65)),
    AMBER("amber", Color(0xFFFFBE5C), Color(0xFFFFD085), Color(0xFFA8690B), Color(0xFFD9890F), Color(0x52FFBE5C), Color(0x3DA8690B)),
    GREEN("green", Color(0xFF6FD98E), Color(0xFF93E6AA), Color(0xFF238A4C), Color(0xFF2F9A57), Color(0x4D6FD98E), Color(0x3D238A4C)),
    ;

    /** The swatch shown in the picker (the same in both themes). */
    val swatch: Color get() = dark

    val palette: AccentPalette get() = AccentPalette(dark, darkText, light, lightText, glowDark, glowLight)

    companion object {
        const val PREF_KEY = "accent_theme"
        fun fromKey(key: String?) = entries.firstOrNull { it.key == key } ?: BLUE

        fun get(context: Context): AccentTheme =
            fromKey(PreferenceManager.getDefaultSharedPreferences(context).getString(PREF_KEY, null))

        /** Persists the choice; every composition that reads [rememberAccentTheme] cross-fades to it at once. */
        fun set(context: Context, accent: AccentTheme) {
            PreferenceManager.getDefaultSharedPreferences(context).edit().putString(PREF_KEY, accent.key).apply()
        }
    }
}

/** The stored accent, live: changes when [AccentTheme.set] is called anywhere. */
@Composable
fun rememberAccentTheme(context: Context): AccentTheme {
    var accent by remember(context) { mutableStateOf(AccentTheme.get(context)) }
    DisposableEffect(context) {
        val prefs = PreferenceManager.getDefaultSharedPreferences(context)
        val l = SharedPreferences.OnSharedPreferenceChangeListener { _, key -> if (key == AccentTheme.PREF_KEY) accent = AccentTheme.get(context) }
        prefs.registerOnSharedPreferenceChangeListener(l)
        onDispose { prefs.unregisterOnSharedPreferenceChangeListener(l) }
    }
    return accent
}

fun contrastRatio(fg: Color, bg: Color): Double {
    val a = fg.compositeOver(bg).luminance() + 0.05
    val b = bg.luminance() + 0.05
    return maxOf(a, b) / minOf(a, b).toDouble()
}

/** [c] moved toward [toward] until it reaches [min]:1 on [on] (or as far as it goes). */
internal fun ensureContrast(c: Color, on: Color, min: Double, toward: Color): Color {
    var x = c
    var i = 0
    while (contrastRatio(x, on) < min && i++ < 20) x = lerp(x, toward, 0.08f)
    return x
}

/** Whether tokens belong to a high-contrast palette (no glow): those ignore the accent choice. */
val DeskLinkColors.isHighContrast: Boolean get() = glow == Color.Transparent

/** These tokens with every accent-derived colour recomputed from [a]. High-contrast palettes come back unchanged. */
fun DeskLinkColors.withAccent(a: AccentTheme): DeskLinkColors = withAccent(a.palette)

fun DeskLinkColors.withAccent(a: AccentPalette): DeskLinkColors {
    if (isHighContrast) return this
    val ink = Color(0xFF0A0F1E)
    return if (isDark) {
        val accent = a.dark
        copy(
            accent = accent, accentText = a.darkText, onAccent = ink,
            // Over the card, not the page: a tonal button on a dark card was the same shade as the card. Dim words stay readable on it.
            accentContainer = ensureContrast(accent.copy(alpha = 0.22f).compositeOver(surface), textDim, 4.5, surface),
            onAccentContainer = lerp(a.darkText, Color.White, 0.6f),
            primaryContainer = accent.copy(alpha = 0.38f).compositeOver(bg),
            onPrimaryContainer = lerp(a.darkText, Color.White, 0.75f),
            glow = a.glowDark,
        )
    } else {
        val accent = ensureContrast(a.light, Color.White, 4.5, Color.Black)
        val text = ensureContrast(a.light, bg, 4.5, Color.Black)
        copy(
            accent = accent, accentText = text, onAccent = Color.White,
            accentContainer = accent.copy(alpha = 0.14f).compositeOver(bg),
            onAccentContainer = lerp(accent, Color.Black, 0.55f),
            primaryContainer = accent.copy(alpha = 0.2f).compositeOver(bg),
            onPrimaryContainer = lerp(accent, Color.Black, 0.6f),
            glow = a.glowLight,
        )
    }
}

/** "Match wallpaper colours": the accent tokens from the Material You scheme. */
fun DeskLinkColors.withDynamic(scheme: androidx.compose.material3.ColorScheme): DeskLinkColors =
    if (isHighContrast) this else copy(
        accent = scheme.primary, accentText = scheme.primary, onAccent = scheme.onPrimary,
        accentContainer = scheme.primaryContainer, onAccentContainer = scheme.onPrimaryContainer,
        primaryContainer = scheme.primaryContainer, onPrimaryContainer = scheme.onPrimaryContainer,
        glow = scheme.primary.copy(alpha = if (isDark) 0.35f else 0.28f),
    )

/** The six colours an accent supplies (the design's `ACC` row): a preset's own, or [deriveAccent] from one custom colour. */
data class AccentPalette(val dark: Color, val darkText: Color, val light: Color, val lightText: Color, val glowDark: Color, val glowLight: Color)

/** The stored choice: one of the presets, or ([preset] == null) the person's own colour [custom] (opaque ARGB). */
data class AccentChoice(val preset: AccentTheme?, val custom: Int = DEFAULT_CUSTOM) {
    val palette: AccentPalette get() = preset?.palette ?: deriveAccent(custom)
    /** The disc shown for it in the picker. */
    val swatch: Color get() = preset?.swatch ?: Color(custom)

    companion object {
        const val CUSTOM_KEY = "custom"
        const val PREF_CUSTOM = "accent_custom"
        /** Where the picker starts when nothing custom was chosen before (the blue preset's dark colour). */
        val DEFAULT_CUSTOM: Int = 0xFFA9B4FF.toInt()

        fun get(context: Context): AccentChoice {
            val p = PreferenceManager.getDefaultSharedPreferences(context)
            val custom = p.getInt(PREF_CUSTOM, DEFAULT_CUSTOM) or OPAQUE
            return if (p.getString(AccentTheme.PREF_KEY, null) == CUSTOM_KEY) AccentChoice(null, custom) else AccentChoice(AccentTheme.get(context), custom)
        }

        fun set(context: Context, choice: AccentChoice) {
            val e = PreferenceManager.getDefaultSharedPreferences(context).edit()
            if (choice.preset == null) e.putString(AccentTheme.PREF_KEY, CUSTOM_KEY).putInt(PREF_CUSTOM, choice.custom or OPAQUE)
            else e.putString(AccentTheme.PREF_KEY, choice.preset.key) // the saved custom colour stays for next time
            e.apply()
        }
    }
}

private val OPAQUE = 0xFF000000.toInt()

/** The stored choice, live: changes when [AccentChoice.set] or [AccentTheme.set] is called anywhere. */
@Composable
fun rememberAccentChoice(context: Context): AccentChoice {
    var choice by remember(context) { mutableStateOf(AccentChoice.get(context)) }
    DisposableEffect(context) {
        val prefs = PreferenceManager.getDefaultSharedPreferences(context)
        val l = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
            if (key == AccentTheme.PREF_KEY || key == AccentChoice.PREF_CUSTOM) choice = AccentChoice.get(context)
        }
        prefs.registerOnSharedPreferenceChangeListener(l)
        onDispose { prefs.unregisterOnSharedPreferenceChangeListener(l) }
    }
    return choice
}

/** "#RRGGBB" (the "#" optional, also "RGB"); alpha is never read. Null when it is not a colour. */
fun parseAccentHex(text: String): Int? {
    val h = text.trim().removePrefix("#")
    val full = if (h.length == 3 && h.all { it.isHex() }) h.map { "$it$it" }.joinToString("") else h
    if (full.length != 6 || !full.all { it.isHex() }) return null
    return OPAQUE or full.toInt(16)
}

private fun Char.isHex() = this in '0'..'9' || this in 'a'..'f' || this in 'A'..'F'

/**
 * The colours the custom picker offers ready-made, as the desktop's colour dialog does (the GNOME palette): seven families across
 * (blue, green, yellow, orange, red, purple, brown), three shades down. Any of them can still be fine-tuned; [deriveAccent] adjusts the
 * lightness per theme, so even the pale and the dark ones stay readable.
 */
val ACCENT_PALETTE: List<List<Int>> = listOf(
    listOf(0x62A0EA, 0x57E389, 0xF8E45C, 0xFFA348, 0xED333B, 0xC061CB, 0xB5835A),
    listOf(0x3584E4, 0x33D17A, 0xF6D32D, 0xFF7800, 0xE01B24, 0x9141AC, 0x986A44),
    listOf(0x1A5FB4, 0x26A269, 0xE5A50A, 0xC64600, 0xA51D2D, 0x613583, 0x63452C),
).map { row -> row.map { OPAQUE or it } }

fun accentHex(argb: Int): String = "#%06X".format(argb and 0xFFFFFF)

/** [argb] as hue 0..360, saturation and value 0..1 (the picker's square). */
fun accentToHsv(argb: Int): FloatArray {
    val r = (argb shr 16 and 255) / 255f; val g = (argb shr 8 and 255) / 255f; val b = (argb and 255) / 255f
    val mx = maxOf(r, g, b); val mn = minOf(r, g, b); val d = mx - mn
    val h = when {
        d == 0f -> 0f
        mx == r -> 60f * (((g - b) / d) % 6f)
        mx == g -> 60f * ((b - r) / d + 2f)
        else -> 60f * ((r - g) / d + 4f)
    }
    return floatArrayOf(if (h < 0) h + 360f else h, if (mx == 0f) 0f else d / mx, mx)
}

fun accentFromHsv(h: Float, s: Float, v: Float): Int {
    val c = Color.hsv(h.coerceIn(0f, 360f).let { if (it >= 360f) 0f else it }, s.coerceIn(0f, 1f), v.coerceIn(0f, 1f))
    return OPAQUE or ((c.red * 255f + 0.5f).toInt() shl 16) or ((c.green * 255f + 0.5f).toInt() shl 8) or (c.blue * 255f + 0.5f).toInt()
}

/**
 * The accent palette for one picked colour, as the desktop does (`accent.rs`: derive_dark / derive_light): the hue and a capped chroma
 * are kept, the lightness is set per theme in OKLCH so the result reads on ink (dark, text) and on paper (light, text).
 * Any input is fine: greys stay grey, black and white come out as a mid grey accent, alpha is ignored.
 */
fun deriveAccent(argb: Int): AccentPalette {
    val c = Color(OPAQUE or (argb and 0xFFFFFF))
    val (_, a, b) = toOklab(c)
    val chroma = minOf(kotlin.math.sqrt(a * a + b * b), 0.17f)
    val hue = kotlin.math.atan2(b, a)
    fun at(l: Float) = fromOklch(l, chroma, hue)
    val dark = at(0.78f); val light = at(0.50f)
    return AccentPalette(dark, at(0.85f), light, at(0.57f), dark.copy(alpha = 0.34f), light.copy(alpha = 0.26f))
}

private fun lin(x: Float) = if (x <= 0.04045f) x / 12.92f else Math.pow(((x + 0.055f) / 1.055f).toDouble(), 2.4).toFloat()
private fun gam(x: Float) = if (x <= 0.0031308f) 12.92f * x else (1.055 * Math.pow(x.toDouble(), 1 / 2.4) - 0.055).toFloat()

private fun toOklab(c: Color): Triple<Float, Float, Float> {
    val r = lin(c.red); val g = lin(c.green); val b = lin(c.blue)
    val l = Math.cbrt((0.4122214708f * r + 0.5363325363f * g + 0.0514459929f * b).toDouble()).toFloat()
    val m = Math.cbrt((0.2119034982f * r + 0.6806995451f * g + 0.1073969566f * b).toDouble()).toFloat()
    val s = Math.cbrt((0.0883024619f * r + 0.2817188376f * g + 0.6299787005f * b).toDouble()).toFloat()
    return Triple(0.2104542553f * l + 0.7936177850f * m - 0.0040720468f * s, 1.9779984951f * l - 2.4285922050f * m + 0.4505937099f * s, 0.0259040371f * l + 0.7827717662f * m - 0.8086757660f * s)
}

/** The colour at lightness [l], chroma [chroma] (reduced until it fits the sRGB gamut) and hue [h] (radians). */
private fun fromOklch(l: Float, chroma: Float, h: Float): Color {
    fun rgb(cc: Float): FloatArray {
        val a = cc * kotlin.math.cos(h); val b = cc * kotlin.math.sin(h)
        val l_ = l + 0.3963377774f * a + 0.2158037573f * b
        val m_ = l - 0.1055613458f * a - 0.0638541728f * b
        val s_ = l - 0.0894841775f * a - 1.2914855480f * b
        val x = l_ * l_ * l_; val y = m_ * m_ * m_; val z = s_ * s_ * s_
        return floatArrayOf(4.0767416621f * x - 3.3077115913f * y + 0.2309699292f * z, -1.2684380046f * x + 2.6097574011f * y - 0.3413193965f * z, -0.0041960863f * x - 0.7034186147f * y + 1.7076147010f * z)
    }
    fun fits(v: FloatArray) = v.all { it in -0.0005f..1.0005f }
    var lo = 0f; var hi = chroma
    if (!fits(rgb(hi))) { repeat(18) { val mid = (lo + hi) / 2; if (fits(rgb(mid))) lo = mid else hi = mid }; hi = lo }
    val v = rgb(hi)
    return Color(gam(v[0].coerceIn(0f, 1f)), gam(v[1].coerceIn(0f, 1f)), gam(v[2].coerceIn(0f, 1f)))
}
