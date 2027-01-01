/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.TextAndTrailing
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.pressScale
import androidx.compose.foundation.shape.RoundedCornerShape
import org.desklink.mobile.ui.compose.tokens

/**
 * A flat list row (Pixel style): a monochrome 24 dp glyph, the title, one dim line, and a chevron or a [pill] at the end; the
 * whole row is the target. TalkBack hears [spoken] (name, state, line) and the click label [label].
 */
@Composable
internal fun ActionRow(
    @DrawableRes icon: Int,
    title: String,
    line: String,
    spoken: String,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    /** What the row does first, as a small button at its end ("Turn on", "Allow"); unset: it just opens. */
    pill: String? = null,
    dimmed: Boolean = false,
    divider: Boolean = true,
    /** The width the glyph is centred in: 40 where the list also has pictures (Recently), else 24. */
    iconBox: Dp = 24.dp,
    /** Set: a row of a grouped card with a tinted 40 dp icon tile (the "All actions" look, see [inGroup]). Unset: the flat list row. */
    hue: androidx.compose.ui.graphics.Color? = null,
    /** With [hue]: a tile of the "All actions" grid instead of a row. */
    tile: Boolean = false,
) {
    val t = tokens
    if (hue != null && tile) { ActionTile(icon, title, line, spoken, label, onClick, modifier, pill, dimmed, hue); return }
    if (hue != null) { HuedRow(icon, title, line, spoken, label, onClick, modifier, pill, dimmed, hue, divider); return }
    Column(modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClickLabel = label, onClick = onClick)
                // One stop for TalkBack: "Glide. One step needed. arch-desk is asking to use Glide", then "double-tap to Allow".
                .clearAndSetSemantics {
                    contentDescription = spoken
                    role = Role.Button
                    onClick(label) { onClick(); true }
                }
                .heightIn(min = 64.dp)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Box(Modifier.width(iconBox), contentAlignment = Alignment.Center) {
                Icon(painterResource(icon), contentDescription = null, tint = if (dimmed) t.textFaint else t.textDim, modifier = Modifier.size(24.dp))
            }
            TextAndTrailing(
                Modifier.weight(1f),
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(title, style = DeskLinkType.rowTitle, color = if (dimmed) t.textDim else t.text)
                        Text(line, style = DeskLinkType.rowSummary, color = t.textDim)
                    }
                },
                trailing = {
                    if (pill != null) Pill(pill) else Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                },
            )
        }
        if (divider) Box(Modifier.fillMaxWidth().padding(start = 32.dp + iconBox, end = 16.dp).height(1.dp).background(t.hairline))
    }
}

/**
 * A row of a grouped list ("All actions"): 40 dp tinted tile, title 14.5/600, line 12/500 dim (two lines, whole at a large
 * font), a faint 16 dp chevron, a 64 dp target, and an inset hairline under it unless it is the group's last. Transparent:
 * the group it sits in ([inGroup]) is the surface.
 */
@Composable
private fun HuedRow(
    @DrawableRes icon: Int, title: String, line: String, spoken: String, label: String, onClick: () -> Unit, modifier: Modifier,
    pill: String?, dimmed: Boolean, hue: androidx.compose.ui.graphics.Color, divider: Boolean,
) {
    val t = tokens
    val tint = t.hueTint(hue)
    val large = androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE
    Column(modifier.fillMaxWidth()) {
    Row(
        Modifier.fillMaxWidth()
            .clickable(role = Role.Button, onClickLabel = label, onClick = onClick)
            .clearAndSetSemantics {
                contentDescription = spoken
                role = Role.Button
                onClick(label) { onClick(); true }
            }
            .heightIn(min = 64.dp)
            .padding(if (large) 12.dp else 15.dp),
        // Large text wraps to several lines: the tile stays beside the name, not adrift in the middle of the words.
        verticalAlignment = if (large) Alignment.Top else Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (large) 10.dp else 14.dp),
    ) {
        // Large text gives the words the width: a 32 dp tile, no chevron, tighter padding.
        Box(Modifier.size(if (large) 32.dp else 40.dp).background(tint.tile, RoundedCornerShape(if (large) 10.dp else 13.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = if (dimmed) t.textFaint else tint.glyph, modifier = Modifier.size(if (large) 16.dp else 20.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, fontSize = 14.5.sp, lineHeight = 20.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold, color = if (dimmed) t.textDim else t.text)
            Text(line, fontSize = 12.sp, lineHeight = 16.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.Medium, color = t.textDim, maxLines = if (large) Int.MAX_VALUE else 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            // Large text: the pill goes under the words instead of taking width from them.
            if (large && pill != null) Box(Modifier.padding(top = 4.dp)) { Pill(pill) }
        }
        if (large) Unit else if (pill != null) Pill(pill) else Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(16.dp))
    }
    if (divider) GroupDivider(if (large) 54.dp else 69.dp)
    }
}

/**
 * One tile of the "All actions" grid, the look of Home's own tiles: the coloured icon at the top, the name and its line at
 * the bottom, and a step still to do ("Turn on") as a pill in the corner. Nothing is cut: a tile grows with its words, and its
 * neighbours with it.
 */
@Composable
private fun ActionTile(
    @DrawableRes icon: Int, title: String, line: String, spoken: String, label: String, onClick: () -> Unit, modifier: Modifier,
    pill: String?, dimmed: Boolean, hue: androidx.compose.ui.graphics.Color,
) {
    val t = tokens
    val tint = t.hueTint(hue)
    val shape = RoundedCornerShape(22.dp)
    Column(
        modifier.pressScale().clip(shape).glass(shape)
            .clickable(role = Role.Button, onClickLabel = label, onClick = onClick)
            .clearAndSetSemantics {
                contentDescription = spoken
                role = Role.Button
                onClick(label) { onClick(); true }
            }
            .heightIn(min = 124.dp)
            .padding(14.dp),
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
            Box(Modifier.size(40.dp).background(tint.tile, RoundedCornerShape(13.dp)), contentAlignment = Alignment.Center) {
                Icon(painterResource(icon), contentDescription = null, tint = if (dimmed) t.textFaint else tint.glyph, modifier = Modifier.size(20.dp))
            }
            if (pill != null) Pill(pill)
        }
        Column(Modifier.padding(top = 14.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, fontSize = 14.5.sp, lineHeight = 19.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold, color = if (dimmed) t.textDim else t.text)
            Text(line, fontSize = 12.sp, lineHeight = 16.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.Medium, color = t.textDim)
        }
    }
}

/** The hairline between two rows of a group, from where the words start to the group's edge. */
@Composable
internal fun GroupDivider(start: Dp) = Box(Modifier.fillMaxWidth().padding(start = start).height(1.dp).background(tokens.hairline))

/**
 * One row's share of a group's surface: a flat card (the page's surface colour, 20 dp corners) made of consecutive rows of a
 * lazy list, rounded only at the group's [first] and [last] row, so the group reads as one card with no square corner.
 */
@Composable
internal fun Modifier.inGroup(first: Boolean, last: Boolean): Modifier {
    val r = 20.dp
    val shape = RoundedCornerShape(topStart = if (first) r else 0.dp, topEnd = if (first) r else 0.dp, bottomStart = if (last) r else 0.dp, bottomEnd = if (last) r else 0.dp)
    return clip(shape).background(tokens.surface)
}

@Composable
private fun Pill(word: String) {
    val t = tokens
    Box(Modifier.heightIn(min = 28.dp).clip(DeskLinkShape.stadium).background(t.accentContainer).padding(horizontal = 12.dp, vertical = 4.dp), contentAlignment = Alignment.Center) {
        Text(word, fontSize = 12.sp, lineHeight = 16.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold, color = t.onAccentContainer)
    }
}

/** A feature as a flat row: its name, state in one line, and where a step is pending, that step as its button. */
@Composable
internal fun FeatureActionRow(f: Feature, state: HomeState, divider: Boolean, hue: androidx.compose.ui.graphics.Color? = null, modifier: Modifier = Modifier, tile: Boolean = false, onRow: (Feature, FeatureStatus) -> Unit) {
    val status = Everything.status(f, state)
    val args = HomeDerive.peerArgs(androidx.compose.ui.platform.LocalContext.current.resources, state)
    val name = stringResource(f.name, *args)
    val line = stringResource(Everything.line(f, status), *args)
    val label = stringResource(if (f.id == "share-screen" && status == FeatureStatus.Ready && state.live.phoneScreen) R.string.home_stop_sharing else Everything.label(f, status))
    val word = stringResource(Everything.statusWord(status))
    ActionRow(
        f.icon, name, line, spoken = "$name. $word. $line", label = label, onClick = { onRow(f, status) }, modifier = modifier, tile = tile,
        pill = label.takeIf { status is FeatureStatus.Step }, dimmed = status is FeatureStatus.Off, divider = divider, hue = hue,
    )
}

/** Where a feature's row goes from a screen that is not Home: [leave] first when what opens is another screen. */
internal class FeatureHost(
    val openPlayer: () -> Unit,
    val openSound: () -> Unit,
    val openLink: () -> Unit,
    /** Called before something opens a tab or a Settings page, so the screen the row is on goes away first. */
    val leave: () -> Unit = {},
)

/**
 * What a tap on a feature row does, on Home and on "All actions": open it, run its one step (then open its page), look
 * again, or say why not. [resources] words the messages.
 */
internal fun runFeature(f: Feature, status: FeatureStatus, state: HomeState, actions: HomeActions, resources: android.content.res.Resources, host: FeatureHost) {
    fun open() {
        when {
            f.open == Everything.OPEN_PLAYER ->
                if (state.media != null) host.openPlayer() else actions.onMessage(resources.getString(R.string.everything_media_nothing, state.name))
            f.open == PaletteModel.Action.SEND_LINK -> host.openLink()
            f.open == Everything.OPEN_SOUND -> host.openSound()
            else -> {
                if (Everything.navigates(f.open)) host.leave()
                openAction(f.open, actions) { host.openLink() }
            }
        }
    }
    when (Everything.action(status)) {
        RowAction.OPEN -> open()
        RowAction.STEP -> {
            val step = (status as FeatureStatus.Step).step
            actions.onFeatureStep(f.id, step)
            if (Everything.opensAfter(f, step)) open()
        }
        RowAction.RETRY -> actions.onRetry()
        RowAction.EXPLAIN -> (status as FeatureStatus.Off).let { off ->
            off.why?.let { actions.onMessage(resources.getString(it, *HomeDerive.peerArgs(resources, state))) } ?: actions.onBlocked(f.action ?: f.id, resources.getString(f.name, *HomeDerive.peerArgs(resources, state)), off.blocker)
        }
    }
}
