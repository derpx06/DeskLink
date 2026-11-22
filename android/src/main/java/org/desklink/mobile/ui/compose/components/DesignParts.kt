/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.tokens

// The design's shared parts (docs/design/DESIGN-CONTRACT.md): neutral glass, hairlines, tinted icons, no cards where the design has none.

private val Radius12 = RoundedCornerShape(12.dp)
private val Radius16 = RoundedCornerShape(16.dp)
private val Radius20 = RoundedCornerShape(20.dp)
private val Radius28 = RoundedCornerShape(28.dp)

/** A neutral glass surface: [DeskLinkColors.glass] fill and a hairline, [shape]. The one recipe every glass part uses. */
@Composable
fun Modifier.glass(shape: androidx.compose.ui.graphics.Shape = Radius20, strong: Boolean = false): Modifier {
    val t = tokens
    return background(if (strong) t.glassStrong else t.glass, shape).border(1.dp, t.hairline, shape)
}

/** The accent gradient of primary controls, the current-tab pill and the app mark: accent text colour into accent. */
@Composable
fun accentGradient(): Brush = tokens.let { Brush.linearGradient(listOf(it.accentText, it.accent)) }

// ---- header -----------------------------------------------------------------------------------------

/** The real DeskLink mark (monitor + phone) on a white tile. Appears once per screen: in the greeting on a phone, at the top of the rail on a tablet. */
@Composable
fun AppMark(modifier: Modifier = Modifier, size: Dp = 40.dp) {
    Box(
        modifier.size(size).background(Brush.verticalGradient(listOf(org.desklink.mobile.ui.compose.DeskLinkFixed.markTop, org.desklink.mobile.ui.compose.DeskLinkFixed.markBottom)), RoundedCornerShape(size * 0.32f)).padding(size * 0.12f),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(R.drawable.desklink_mark), contentDescription = stringResource(R.string.app_mark_description), tint = Color.Unspecified, modifier = Modifier.size(size * 0.76f))
    }
}

@StringRes
fun greetingFor(hour: Int): Int = when {
    hour < 5 -> R.string.greeting_night
    hour < 12 -> R.string.greeting_morning
    hour < 17 -> R.string.greeting_afternoon
    else -> R.string.greeting_evening
}

/** A round 48 dp glass button with one icon (search, profile). */
@Composable
fun RoundIconButton(@DrawableRes icon: Int, description: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    Box(modifier.size(48.dp).pressScale().clip(CircleShape).clickable(role = Role.Button, onClickLabel = description, onClick = onClick), contentAlignment = Alignment.Center) {
        Box(Modifier.size(44.dp).glass(CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = description, tint = t.text, modifier = Modifier.size(20.dp))
        }
    }
}

/**
 * The top row of Home: the mark (phone only: [showMark] false on a tablet, whose rail carries it), "Good morning" and "Welcome back",
 * search and profile at the end. [hour] is the clock's hour (a test passes its own).
 */
@Composable
fun GreetingBar(
    onSearch: () -> Unit,
    onProfile: () -> Unit,
    modifier: Modifier = Modifier,
    showMark: Boolean = true,
    hour: Int = java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY),
) {
    val t = tokens
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (showMark) AppMark()
        Column(Modifier.weight(1f)) {
            Text(stringResource(greetingFor(hour)), style = DeskLinkType.greeting, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(stringResource(R.string.greeting_welcome_back), style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        RoundIconButton(R.drawable.sym_search, stringResource(R.string.greeting_search), onSearch)
        RoundIconButton(R.drawable.sym_person, stringResource(R.string.greeting_profile), onProfile)
    }
}

/** "manas-82xf" splits into the light "manas-" and the bold "82xf"; a name without a short suffix stays whole. */
fun splitDeviceName(name: String): Pair<String, String> {
    val i = name.lastIndexOf('-')
    return if (i in 1 until name.length - 1 && name.length - i - 1 <= 6) name.substring(0, i + 1) to name.substring(i + 1) else name to ""
}

/**
 * The connected computer, with no card around it: a status dot and line ("Connected · Wi-Fi · 33 ms"), the big name (46 sp light, bold
 * suffix; 62 on a tablet) and one summary line. [below] (the Now Playing chip and the three buttons) goes under it.
 */
@Composable
fun DeviceHeader(
    name: String,
    status: String,
    statusColor: Color,
    modifier: Modifier = Modifier,
    detail: String? = null,
    summary: String? = null,
    wide: Boolean = false,
    trailing: @Composable (() -> Unit)? = null,
    below: @Composable ColumnScope.() -> Unit = {},
) {
    val t = tokens
    val (light, bold) = splitDeviceName(name)
    val lightStyle = if (wide) DeskLinkType.homeNameWide else DeskLinkType.homeName
    val boldStyle = if (wide) DeskLinkType.homeNameWideBold else DeskLinkType.homeNameBold
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.size(7.dp).background(statusColor, CircleShape))
                Text(
                    buildAnnotatedString {
                        withStyle(androidx.compose.ui.text.SpanStyle(color = statusColor, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold)) { append(status) }
                        if (detail != null) append(" · $detail")
                    },
                    style = DeskLinkType.meta, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
            }
            trailing?.invoke()
        }
        CappedFontScale(1.2f) { Text(
            buildAnnotatedString {
                withStyle(lightStyle.toSpanStyle()) { append(light) }
                if (bold.isNotEmpty()) withStyle(boldStyle.toSpanStyle()) { append(bold) }
            },
            style = lightStyle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading(); contentDescription = name },
        ) }
        if (summary != null) Text(summary, style = DeskLinkType.rowSummary, color = t.textDim)
        Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp), content = below)
    }
}

// ---- buttons and shortcuts ----------------------------------------------------------------------------

/** One of Home's three equal buttons: neutral glass, a lightly tinted icon, a 13/500 label. At least 84 dp tall, a 48 dp target at any size. */
@Composable
fun ActionButton(@DrawableRes icon: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, hue: Color = IconHues.computer, enabled: Boolean = true) {
    val t = tokens
    val tint = t.hueTint(hue)
    CappedFontScale(1.3f) { Column(
        modifier.heightIn(min = 84.dp).pressScale().glass(Radius20).clip(Radius20)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).graphicsLayer { alpha = if (enabled) 1f else 0.5f }
            .padding(horizontal = 8.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Box(Modifier.size(32.dp).background(tint.tile, Radius12), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = tint.glyph, modifier = Modifier.size(20.dp))
        }
        Spacer(Modifier.height(6.dp))
        Text(label, style = DeskLinkType.label, color = t.text, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
    } }
}

/** A shortcut: no card, a 56 dp tinted icon tile and its label under it. Four to a row on Home. */
@Composable
fun ShortcutItem(@DrawableRes icon: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, hue: Color = IconHues.clipboard, enabled: Boolean = true) {
    val t = tokens
    val tint = t.hueTint(hue)
    CappedFontScale(1.3f) { Column(
        modifier.pressScale().clip(Radius16).clickable(enabled = enabled, role = Role.Button, onClick = onClick).heightIn(min = 48.dp)
            .graphicsLayer { alpha = if (enabled) 1f else 0.5f }.padding(vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(56.dp).background(tint.tile, RoundedCornerShape(18.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = tint.glyph, modifier = Modifier.size(24.dp))
        }
        Spacer(Modifier.height(6.dp))
        Text(label, style = DeskLinkType.metaSmall, color = t.textDim, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
    } }
}

enum class PillKind { PRIMARY, GLASS, TEXT }

/** A stadium button, 48 dp tall at least: PRIMARY (accent gradient), GLASS (neutral) or TEXT (the accent word alone). */
@Composable
fun PillButton(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, kind: PillKind = PillKind.PRIMARY, @DrawableRes icon: Int? = null, enabled: Boolean = true) {
    val t = tokens
    val shape = DeskLinkShape.stadium
    val fg = when (kind) { PillKind.PRIMARY -> t.onAccent; PillKind.GLASS -> t.text; PillKind.TEXT -> t.accentText }
    val base = modifier.heightIn(min = 48.dp).pressScale().clip(shape)
    val filled = when (kind) {
        PillKind.PRIMARY -> base.background(accentGradient(), shape)
        PillKind.GLASS -> base.glass(shape, strong = true)
        PillKind.TEXT -> base
    }
    Row(
        filled.clickable(enabled = enabled, role = Role.Button, onClick = onClick).graphicsLayer { alpha = if (enabled) 1f else 0.5f }.padding(horizontal = 20.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        if (icon != null) Icon(painterResource(icon), contentDescription = null, tint = fg, modifier = Modifier.size(20.dp))
        Text(label, style = DeskLinkType.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = fg, maxLines = 2, textAlign = TextAlign.Center)
    }
}

// ---- structure ------------------------------------------------------------------------------------------

/** The Now Playing chip: cover, title, artist, a thin progress line and a play/pause button. The whole chip opens Now Playing. [progress] 0..1. */
@Composable
fun NowPlayingChip(
    title: String,
    artist: String,
    progress: Float,
    playing: Boolean,
    onOpen: () -> Unit,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
    toggleLabel: String,
    cover: (@Composable BoxScope.() -> Unit)? = null,
) {
    val t = tokens
    Row(
        modifier.fillMaxWidth().glass(Radius20).clip(Radius20).clickable(role = Role.Button, onClick = onOpen).padding(start = 10.dp, top = 8.dp, bottom = 8.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(44.dp).clip(Radius12).background(accentGradient()), contentAlignment = Alignment.Center) {
            if (cover != null) cover() else Icon(painterResource(R.drawable.sym_music_note), contentDescription = null, tint = t.onAccent, modifier = Modifier.size(22.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = DeskLinkType.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = t.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(artist, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Box(Modifier.fillMaxWidth().height(2.dp).background(t.hairline, CircleShape)) {
                Box(Modifier.fillMaxWidth(progress.coerceIn(0f, 1f)).height(2.dp).background(t.text, CircleShape))
            }
        }
        Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = toggleLabel, onClick = onToggle), contentAlignment = Alignment.Center) {
            Box(Modifier.size(40.dp).background(t.inverse, CircleShape), contentAlignment = Alignment.Center) {
                Icon(painterResource(if (playing) R.drawable.sym_pause else R.drawable.sym_play_arrow), contentDescription = toggleLabel, tint = t.onInverse, modifier = Modifier.size(20.dp))
            }
        }
    }
}

/**
 * A document preview tile ("Just arrived"): a tinted preview with a kind badge ("PDF"), the name and the size under it. [preview] draws
 * a thumbnail; without it the tile shows the hue and faint text lines.
 */
@Composable
fun FileTile(
    name: String,
    meta: String,
    kind: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    hue: Color = IconHues.bucket,
    preview: (@Composable BoxScope.() -> Unit)? = null,
) {
    val t = tokens
    CappedFontScale(1.3f) { Column(modifier.pressScale().clickable(role = Role.Button, onClick = onClick), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(
            Modifier.fillMaxWidth().height(112.dp).clip(Radius20).background(if (t.isHighContrast) Brush.verticalGradient(listOf(t.surface2, t.surface2)) else Brush.verticalGradient(listOf(hue.copy(alpha = 0.55f), hue.copy(alpha = 0.18f)))).border(1.dp, t.hairline, Radius20),
        ) {
            if (preview != null) preview() else Column(Modifier.align(Alignment.Center).fillMaxWidth().padding(horizontal = 18.dp).padding(top = 28.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                repeat(3) { Box(Modifier.fillMaxWidth().height(3.dp).background(t.text.copy(alpha = 0.18f), CircleShape)) }
            }
            Text(
                kind, style = DeskLinkType.micro, color = DarkLabel,
                modifier = Modifier.align(Alignment.BottomStart).padding(8.dp).background(org.desklink.mobile.ui.compose.DeskLinkFixed.overPictureBg, RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        Text(name, style = DeskLinkType.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(meta, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
    } }
}

private val DarkLabel get() = org.desklink.mobile.ui.compose.DeskLinkFixed.overPicture

/** A terminal session as a dark block: its name and size above, the last lines (mono) and a cursor. */
@Composable
fun TerminalPreviewBlock(name: String, meta: String, lines: List<String>, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null) {
    val t = tokens
    Column(modifier.fillMaxWidth().then(if (onClick != null) Modifier.pressScale().clip(Radius20).clickable(role = Role.Button, onClick = onClick) else Modifier), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(name, style = DeskLinkType.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = t.text, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(meta, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 1)
        }
        Column(Modifier.fillMaxWidth().background(t.terminalBg, Radius20).border(1.dp, t.hairline, Radius20).padding(14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            lines.takeLast(4).forEach { line ->
                val ok = line.startsWith("PASS") || line.contains("✓")
                Text(line, style = DeskLinkType.monoSmall, color = if (ok) t.mintOnTerminal else t.terminalFg, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Box(Modifier.padding(top = 2.dp).size(width = 7.dp, height = 13.dp).background(t.terminalFg))
        }
    }
}

private val org.desklink.mobile.ui.compose.DeskLinkColors.mintOnTerminal get() = org.desklink.mobile.ui.compose.DarkTokens.mint

/** A list row: a 54 x 70 thumbnail (or [leading]), title, a dim meta line and a chevron. [selected] lifts it onto strong glass (the open item in a two-pane list). */
@Composable
fun ListRow(
    title: String,
    meta: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    chevron: Boolean = true,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val t = tokens
    Row(
        modifier.fillMaxWidth().clip(Radius16)
            .then(if (selected) Modifier.glass(Radius16, strong = true) else Modifier)
            .selectable(selected = selected, role = Role.Button, onClick = onClick)
            .heightIn(min = 72.dp).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (leading != null) Box(Modifier.size(width = 54.dp, height = 70.dp).clip(Radius12)) { leading() }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(meta, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        trailing?.invoke()
        if (chevron) Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(20.dp))
    }
}

/** A row of filters ("All", "Images", ...): one is selected. Scrolls sideways when it does not fit. */
@Composable
fun FilterChips(options: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        options.forEachIndexed { i, label -> DeskFilterChip(label, i == selected, { onSelect(i) }) }
    }
}

/** The translucent, 28 dp rounded pane on the right of a two-pane screen (a PDF, a note, a terminal, a settings page). */
@Composable
fun DetailPane(modifier: Modifier = Modifier, padding: Dp = 20.dp, content: @Composable ColumnScope.() -> Unit) {
    val t = tokens
    Column(
        modifier.background(t.glass, Radius28).border(1.dp, t.hairline, Radius28).clip(Radius28).padding(padding),
        content = content,
    )
}
