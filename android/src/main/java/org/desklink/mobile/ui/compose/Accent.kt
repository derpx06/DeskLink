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
    BLUE("blue", Color(0xFF6F9BFF), Color(0xFF8FB4FF), Color(0xFF2F5FDB), Color(0xFF4A78EE), Color(0x596F9BFF), Color(0x4D6F9BFF)),
    TEAL("teal", Color(0xFF3FCFB4), Color(0xFF6FE0CB), Color(0xFF13927B), Color(0xFF19A98C), Color(0x523FCFB4), Color(0x4219A98C)),
    VIOLET("violet", Color(0xFFA58BFF), Color(0xFFBBA8FF), Color(0xFF6A46E0), Color(0xFF7A5AF0), Color(0x57A58BFF), Color(0x426A46E0)),
    ROSE("rose", Color(0xFFFF7A9C), Color(0xFFFF9AB5), Color(0xFFC93A65), Color(0xFFE0517A), Color(0x52FF7A9C), Color(0x3DC93A65)),
    AMBER("amber", Color(0xFFFFBE5C), Color(0xFFFFD085), Color(0xFFA8690B), Color(0xFFD9890F), Color(0x52FFBE5C), Color(0x3DA8690B)),
    GREEN("green", Color(0xFF6FD98E), Color(0xFF93E6AA), Color(0xFF238A4C), Color(0xFF2F9A57), Color(0x4D6FD98E), Color(0x3D238A4C)),
    ;

    /** The swatch shown in the picker (the same in both themes). */
    val swatch: Color get() = dark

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
fun DeskLinkColors.withAccent(a: AccentTheme): DeskLinkColors {
    if (isHighContrast) return this
    val ink = Color(0xFF0A0F1E)
    return if (isDark) {
        val accent = a.dark
        copy(
            accent = accent, accentText = a.darkText, onAccent = ink,
            accentContainer = accent.copy(alpha = 0.22f).compositeOver(bg),
            onAccentContainer = lerp(a.darkText, Color.White, 0.6f),
            primaryContainer = accent.copy(alpha = 0.38f).compositeOver(bg),
            onPrimaryContainer = lerp(a.darkText, Color.White, 0.75f),
            glow = a.glowDark,
        )
    } else {
        val accent = ensureContrast(a.light, Color.White, 4.5, Color.Black)
        val text = ensureContrast(a.light, surface, 4.5, Color.Black)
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
