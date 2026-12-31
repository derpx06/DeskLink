/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.settings

import android.os.Build
import androidx.annotation.StringRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.preference.PreferenceManager
import org.desklink.mobile.R
import org.desklink.mobile.ui.ThemeUtil
import org.desklink.mobile.ui.compose.AccentChoice
import org.desklink.mobile.ui.compose.BackgroundChoice
import org.desklink.mobile.ui.compose.rememberBackgroundChoice
import org.desklink.mobile.ui.compose.AccentTheme
import org.desklink.mobile.ui.compose.accentHex
import org.desklink.mobile.ui.compose.rainbowSweepBrush
import org.desklink.mobile.ui.compose.rememberAccentChoice
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.REDUCE_MOTION_KEY
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.components.Haptic
import org.desklink.mobile.ui.compose.components.rememberDeskHaptics
import org.desklink.mobile.ui.compose.tokens

@StringRes
internal fun AccentTheme.label(): Int = when (this) {
    AccentTheme.BLUE -> R.string.accent_blue
    AccentTheme.TEAL -> R.string.accent_teal
    AccentTheme.VIOLET -> R.string.accent_violet
    AccentTheme.ROSE -> R.string.accent_rose
    AccentTheme.AMBER -> R.string.accent_amber
    AccentTheme.GREEN -> R.string.accent_green
}

private val ThemeChoices = listOf(
    ThemeUtil.DEFAULT_MODE to R.string.appearance_theme_system,
    ThemeUtil.DARK_MODE to R.string.appearance_theme_dark,
    ThemeUtil.LIGHT_MODE to R.string.appearance_theme_light,
)

/**
 * Settings > Appearance, as in the design: Theme (System / Dark / Light), Accent colour (six swatches and a custom colour that cross-fade the
 * whole app), Match wallpaper colours (Android 12+, off by default) and Reduce motion (follows the system). Every change applies at once.
 * From 520 dp the choices sit left and a live preview right; below it the preview comes first.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AppearancePage(actions: SettingsActions) {
    val context = LocalContext.current
    val prefs = remember { PreferenceManager.getDefaultSharedPreferences(context) }
    var theme by remember { mutableStateOf(prefs.getString(KEY_APP_THEME, ThemeUtil.DEFAULT_MODE) ?: ThemeUtil.DEFAULT_MODE) }
    var dynamic by remember { mutableStateOf(prefs.getBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, false)) }
    var reduce by remember { mutableStateOf(prefs.getBoolean(REDUCE_MOTION_KEY, false)) }
    val accent = rememberAccentChoice(context)
    val dynamicOn = dynamic && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    var picking by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }

    val preview: @Composable () -> Unit = {
        Card {
            Text(stringResource(R.string.accent_preview_title), style = DeskLinkType.rowTitle, color = tokens.text)
            Text(stringResource(R.string.accent_preview_summary), style = DeskLinkType.rowSummary, color = tokens.textDim)
            val dark = tokens.isDark
            AccentPreview(tokens, stringResource(if (dark) R.string.accent_preview_dark else R.string.accent_preview_light), Modifier.padding(top = 12.dp))
        }
    }
    val choices: @Composable () -> Unit = {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Card {
                Text(stringResource(R.string.settings_theme_title), style = DeskLinkType.rowTitle, color = tokens.text)
                Text(stringResource(R.string.appearance_theme_summary), style = DeskLinkType.rowSummary, color = tokens.textDim)
                Segmented(
                    ThemeChoices.map { stringResource(it.second) }, ThemeChoices.indexOfFirst { it.first == theme }.coerceAtLeast(0),
                    Modifier.padding(top = 12.dp),
                ) { i ->
                    theme = ThemeChoices[i].first
                    prefs.edit { putString(KEY_APP_THEME, theme) }
                    ThemeUtil.applyTheme(theme)
                }
            }
            Card {
                Text(stringResource(R.string.appearance_accent), style = DeskLinkType.rowTitle, color = tokens.text)
                Text(
                    stringResource(
                        when {
                            tokens.isHighContrast -> R.string.appearance_accent_contrast
                            dynamicOn -> R.string.appearance_accent_dynamic
                            accent.preset == null -> R.string.accent_custom_summary
                            else -> R.string.appearance_accent_summary
                        },
                        if (accent.preset == null) "\u2066" + accentHex(accent.custom) + "\u2069" else stringResource(accent.preset.label()),
                    ),
                    style = DeskLinkType.rowSummary, color = tokens.textDim,
                )
                Swatches(accent, enabled = !dynamicOn && !tokens.isHighContrast, Modifier.padding(top = 8.dp), onCustom = { picking = true }) { AccentChoice.set(context, AccentChoice(it, accent.custom)) }
            }
            Card {
                val background = rememberBackgroundChoice(context)
                Text(stringResource(R.string.appearance_background), style = DeskLinkType.rowTitle, color = tokens.text)
                Text(stringResource(R.string.appearance_background_summary), style = DeskLinkType.rowSummary, color = tokens.textDim)
                Segmented(
                    listOf(stringResource(R.string.appearance_background_paper), stringResource(R.string.appearance_background_midnight), stringResource(R.string.appearance_background_tinted)),
                    background.ordinal, Modifier.padding(top = 12.dp),
                ) { i -> BackgroundChoice.set(context, BackgroundChoice.entries[i]) }
            }
            SettingsGroup {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    GroupRow(
                        stringResource(R.string.appearance_wallpaper), subtitle = stringResource(R.string.appearance_wallpaper_summary), checked = dynamic,
                        onClick = {
                            dynamic = !dynamic
                            prefs.edit { putBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, dynamic) }
                            actions.onRecreate()
                        },
                    )
                }
                var serif by remember { mutableStateOf(org.desklink.mobile.ui.compose.SerifTitles.get(context)) }
                GroupRow(
                    stringResource(R.string.appearance_serif_titles), subtitle = stringResource(R.string.appearance_serif_titles_summary), checked = serif,
                    onClick = {
                        serif = !serif
                        prefs.edit { putBoolean(org.desklink.mobile.ui.compose.SerifTitles.PREF_KEY, serif) }
                        actions.onRecreate()
                    },
                )
                GroupRow(
                    stringResource(R.string.appearance_reduce_motion), subtitle = stringResource(R.string.appearance_reduce_motion_summary), checked = reduce,
                    onClick = {
                        reduce = !reduce
                        prefs.edit { putBoolean(REDUCE_MOTION_KEY, reduce) }
                        actions.onRecreate()
                    },
                )
            }
        }
    }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        if (maxWidth >= 520.dp) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.Top) {
                Box(Modifier.weight(1.15f)) { choices() }
                Box(Modifier.weight(1f)) { preview() }
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { preview(); choices() }
        }
    }
    if (picking) {
        AccentPickerSheet(accent.custom, onApply = { AccentChoice.set(context, AccentChoice(null, it)); picking = false }, onDismiss = { picking = false })
    }
}

@Composable
private fun Card(content: @Composable () -> Unit) = GroupCard { Column(Modifier.padding(horizontal = 16.dp, vertical = 14.dp)) { content() } }

/** A pill of choices on a quiet track: the chosen one on the soft accent pill of every other switch (the colour cross-fades). Each choice is 48 dp to touch. */
@Composable
private fun Segmented(labels: List<String>, selected: Int, modifier: Modifier = Modifier, onSelect: (Int) -> Unit) {
    val t = tokens
    val haptics = rememberDeskHaptics()
    // Very large text: the choices stack, each full width, so no word is cut.
    val stacked = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f
    val track = modifier.clip(if (stacked) DeskLinkShape.card else CircleShape).background(t.glassStrong, if (stacked) DeskLinkShape.card else CircleShape)
        .border(1.dp, t.hairline, if (stacked) DeskLinkShape.card else CircleShape).padding(3.dp).selectableGroup()
    val items: @Composable (Boolean) -> Unit = { column ->
        labels.forEachIndexed { i, label ->
            val on = i == selected
            val reduced = LocalReducedMotion.current
            val fill by animateColorAsState(if (!on) Color.Transparent else if (t.isHighContrast) t.accent else t.accent.copy(alpha = if (t.isDark) 0.28f else 0.18f), tween(if (reduced) 0 else 250), label = "seg")
            val ink by animateColorAsState(if (!on) t.textDim else if (t.isHighContrast) t.onAccent else t.text, tween(if (reduced) 0 else 250), label = "segInk")
            Box(
                Modifier.then(if (column) Modifier.fillMaxWidth() else Modifier.widthIn(min = 72.dp)).heightIn(min = 48.dp).clip(CircleShape).background(fill, CircleShape)
                    .selectable(selected = on, role = Role.RadioButton, onClick = { if (!on) haptics.perform(Haptic.TICK); onSelect(i) }).padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center,
            ) { Text(label, style = DeskLinkType.label, color = ink, maxLines = 1) }
        }
    }
    if (stacked) Column(track, verticalArrangement = Arrangement.spacedBy(2.dp)) { items(true) }
    else Row(track, horizontalArrangement = Arrangement.spacedBy(2.dp)) { items(false) }
}

/**
 * The six accent swatches and the custom one: 40 dp discs in 48 dp touch boxes; the chosen one gets a ring and a check. The custom disc is a
 * rainbow with a plus until a colour is chosen, then that colour; it always opens the picker. Dimmed when the wallpaper or high contrast decides.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Swatches(selected: AccentChoice, enabled: Boolean, modifier: Modifier = Modifier, onCustom: () -> Unit, onPick: (AccentTheme) -> Unit) {
    val t = tokens
    val alpha = if (enabled) 1f else 0.4f
    FlowRow(modifier.selectableGroup()) {
        AccentTheme.entries.forEach { a ->
            val name = stringResource(a.label())
            Swatch(selected.preset == a, enabled, name, Modifier.background(a.swatch.copy(alpha = alpha), CircleShape), onClick = { onPick(a) })
        }
        val custom = selected.preset == null
        val name = if (custom) stringResource(R.string.accent_custom_chosen, accentHex(selected.custom)) else stringResource(R.string.accent_custom_pick)
        Swatch(
            custom, enabled, name,
            Modifier.then(if (custom) Modifier.background(Color(selected.custom).copy(alpha = alpha), CircleShape) else Modifier.background(rainbowSweepBrush(), CircleShape).graphicsLayer { this.alpha = alpha }),
            onClick = onCustom,
        ) { if (!custom) Icon(painterResource(R.drawable.ic_add), contentDescription = null, tint = t.bg, modifier = Modifier.size(20.dp)) }
    }
}

@Composable
private fun Swatch(on: Boolean, enabled: Boolean, name: String, disc: Modifier, onClick: () -> Unit, extra: @Composable () -> Unit = {}) {
    val t = tokens
    val haptics = rememberDeskHaptics()
    val ring by animateDpAsState(if (on) 3.dp else 0.dp, tween(if (LocalReducedMotion.current) 0 else 250), label = "ring")
    Box(
        Modifier.size(48.dp).pressScale().clip(CircleShape).selectable(selected = on, enabled = enabled, role = Role.RadioButton, onClick = { haptics.perform(Haptic.TICK); onClick() }).semantics { contentDescription = name },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(40.dp).border(ring, if (on) t.text else Color.Transparent, CircleShape).padding(ring + 2.dp).then(disc), contentAlignment = Alignment.Center) {
            if (on) Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.bg, modifier = Modifier.size(16.dp))
            extra()
        }
    }
}
