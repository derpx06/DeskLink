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
import org.desklink.mobile.ui.compose.AccentTheme
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LocalReducedMotion
import org.desklink.mobile.ui.compose.REDUCE_MOTION_KEY
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.RowGroup
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.rememberAccentTheme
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
 * Settings > Appearance, as in the design: Theme (System / Dark / Light), Accent colour (six swatches that cross-fade the whole app),
 * Match wallpaper colours (Android 12+, off by default) and Reduce motion (follows the system). Every change applies at once.
 */
@Composable
internal fun AppearancePage(actions: SettingsActions) {
    val context = LocalContext.current
    val prefs = remember { PreferenceManager.getDefaultSharedPreferences(context) }
    var theme by remember { mutableStateOf(prefs.getString(KEY_APP_THEME, ThemeUtil.DEFAULT_MODE) ?: ThemeUtil.DEFAULT_MODE) }
    var dynamic by remember { mutableStateOf(prefs.getBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, false)) }
    var reduce by remember { mutableStateOf(prefs.getBoolean(REDUCE_MOTION_KEY, false)) }
    val accent = rememberAccentTheme(context)
    val dynamicOn = dynamic && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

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
                    else -> R.string.appearance_accent_summary
                },
                stringResource(accent.label()),
            ),
            style = DeskLinkType.rowSummary, color = tokens.textDim,
        )
        Swatches(accent, enabled = !dynamicOn && !tokens.isHighContrast, Modifier.padding(top = 8.dp)) { AccentTheme.set(context, it) }
    }
    RowGroup {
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

@Composable
private fun Card(content: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth().glass(DeskLinkShape.card).padding(horizontal = 16.dp, vertical = 14.dp)) { content() }
}

/** A pill of choices on a quiet track: the chosen one fills with the accent (the colour cross-fades). Each choice is 48 dp to touch. */
@Composable
private fun Segmented(labels: List<String>, selected: Int, modifier: Modifier = Modifier, onSelect: (Int) -> Unit) {
    val t = tokens
    Row(
        modifier.clip(CircleShape).background(t.glassStrong, CircleShape).border(1.dp, t.hairline, CircleShape).padding(3.dp).selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        labels.forEachIndexed { i, label ->
            val on = i == selected
            val reduced = LocalReducedMotion.current
            val fill by animateColorAsState(if (on) t.accent else androidx.compose.ui.graphics.Color.Transparent, tween(if (reduced) 0 else 250), label = "seg")
            val ink by animateColorAsState(if (on) t.onAccent else t.textDim, tween(if (reduced) 0 else 250), label = "segInk")
            Box(
                Modifier.weight(1f, fill = false).widthIn(min = 72.dp).heightIn(min = 48.dp).clip(CircleShape).background(fill, CircleShape)
                    .selectable(selected = on, role = Role.RadioButton, onClick = { onSelect(i) }).padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center,
            ) { Text(label, style = DeskLinkType.label, color = ink, maxLines = 1) }
        }
    }
}

/** The six accent swatches: 36 dp discs in a 48 dp touch box; the chosen one gets a ring and a check. Dimmed when the wallpaper or high contrast decides. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Swatches(selected: AccentTheme, enabled: Boolean, modifier: Modifier = Modifier, onPick: (AccentTheme) -> Unit) {
    val t = tokens
    FlowRow(modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        AccentTheme.entries.forEach { a ->
            val on = a == selected
            val ring by animateDpAsState(if (on) 3.dp else 0.dp, tween(250), label = "ring")
            val name = stringResource(a.label())
            Box(
                Modifier.size(48.dp).selectable(selected = on, enabled = enabled, role = Role.RadioButton, onClick = { onPick(a) }).semantics { contentDescription = name },
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(40.dp).border(ring, if (on) t.text else androidx.compose.ui.graphics.Color.Transparent, CircleShape).padding(ring + 2.dp).background(a.swatch.copy(alpha = if (enabled) 1f else 0.4f), CircleShape), contentAlignment = Alignment.Center) {
                    if (on) Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.bg, modifier = Modifier.size(16.dp))
                }
            }
        }
    }
}
