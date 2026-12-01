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
import androidx.compose.ui.graphics.lerp
import androidx.preference.PreferenceManager

/**
 * The page and surface tones the person chose (Settings > Appearance): [PAPER] is the default warm ladder, [MIDNIGHT] a cooler
 * near-black (dark theme only), [TINTED] the same ladder leaning a little towards the accent. Text and accent tokens never change.
 */
enum class BackgroundChoice(val key: String) {
    PAPER("paper"), MIDNIGHT("midnight"), TINTED("tinted");

    companion object {
        const val PREF_KEY = "appearance_background"
        fun fromKey(key: String?) = entries.firstOrNull { it.key == key } ?: PAPER
        fun get(context: Context) = fromKey(PreferenceManager.getDefaultSharedPreferences(context).getString(PREF_KEY, null))
        fun set(context: Context, choice: BackgroundChoice) {
            PreferenceManager.getDefaultSharedPreferences(context).edit().putString(PREF_KEY, choice.key).apply()
        }
    }
}

fun DeskLinkColors.withBackground(choice: BackgroundChoice): DeskLinkColors = when {
    isHighContrast || choice == BackgroundChoice.PAPER -> this
    choice == BackgroundChoice.MIDNIGHT ->
        if (!isDark) this else copy(
            bg = Color(0xFF090A0F), surface = Color(0xFF12141B), surface2 = Color(0xFF1A1D26), raised = Color(0xFF161922),
            sheet = Color(0xFF20232E), navBar = Color(0xFF0F1117),
        )
    else -> {
        val k = if (isDark) 0.07f else 0.05f
        fun tint(c: Color, f: Float = k) = lerp(c, accent, f)
        copy(bg = tint(bg), surface = tint(surface, k * 0.6f), surface2 = tint(surface2, k * 1.4f), raised = tint(raised, k * 0.8f), sheet = tint(sheet, k), navBar = tint(navBar))
    }
}

/** The stored choice, live. */
@Composable
fun rememberBackgroundChoice(context: Context): BackgroundChoice {
    var choice by remember(context) { mutableStateOf(BackgroundChoice.get(context)) }
    DisposableEffect(context) {
        val prefs = PreferenceManager.getDefaultSharedPreferences(context)
        val l = SharedPreferences.OnSharedPreferenceChangeListener { _, key -> if (key == BackgroundChoice.PREF_KEY) choice = BackgroundChoice.get(context) }
        prefs.registerOnSharedPreferenceChangeListener(l)
        onDispose { prefs.unregisterOnSharedPreferenceChangeListener(l) }
    }
    return choice
}

/** "Serif titles" in Appearance: on by default. */
object SerifTitles {
    const val PREF_KEY = "appearance_serif_titles"
    fun get(context: Context): Boolean = PreferenceManager.getDefaultSharedPreferences(context).getBoolean(PREF_KEY, true)
}
