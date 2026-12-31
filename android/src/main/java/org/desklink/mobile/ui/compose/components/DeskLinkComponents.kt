/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.components

import org.desklink.mobile.ui.compose.cardEdge
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.DarkTokens
import android.provider.Settings
import androidx.annotation.DrawableRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.composed
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.tokens

// ---- surfaces -------------------------------------------------------------------------------------

/**
 * The DeskLink card: the surface token, a 1px hairline, radius 20 (Material's `medium`); a soft shadow in light only
 * (dark separates by surface steps). Pressed, the hairline turns accent over 120 ms.
 */
@Composable
fun DeskCard(
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    shape: Shape = MaterialTheme.shapes.medium,
    color: Color = tokens.surface,
    border: Color? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val t = tokens
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val edge by animateColorAsState(border ?: if (pressed) t.accent else t.hairline, tween(DeskLinkMotion.ms(DeskLinkMotion.FAST, rememberReducedMotion())), label = "cardEdge")
    val lifted = if (t.isDark) modifier else modifier.shadow(6.dp, shape, clip = false, ambientColor = Color.Black.copy(alpha = 0.05f), spotColor = Color.Black.copy(alpha = 0.08f))
    if (onClick != null) {
        Surface(onClick = onClick, shape = shape, color = color, border = BorderStroke(1.dp, edge), interactionSource = interaction, modifier = lifted) {
            Column(content = content)
        }
    } else {
        Surface(shape = shape, color = color, border = BorderStroke(1.dp, edge), modifier = lifted) { Column(content = content) }
    }
}

/** A divider between rows inside a card. */
@Composable
fun Hairline(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(1.dp).background(tokens.hairline))
}

/** A glyph on the raised surface in a squircle with a hairline: devices, empty states. */
@Composable
fun GlyphSquircle(@DrawableRes icon: Int, modifier: Modifier = Modifier, size: Dp = 44.dp, dimmed: Boolean = false) {
    val t = tokens
    val shape = RoundedCornerShape(size * 0.28f)
    Box(
        modifier
            .size(size)
            .background(t.surface2, shape)
            .cardEdge(shape),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painterResource(if (icon > 0) icon else R.drawable.ic_device_desktop_32dp),
            contentDescription = null,
            tint = if (dimmed) t.textFaint else t.text,
            modifier = Modifier.size(size * 0.5f),
        )
    }
}

/** An accent glyph on the accent's 14% tint: feature cards. */
@Composable
fun AccentSquircle(@DrawableRes icon: Int, modifier: Modifier = Modifier, size: Dp = 36.dp) {
    val t = tokens
    Box(
        modifier
            .size(size)
            .background(t.accent.copy(alpha = 0.14f), MaterialTheme.shapes.small),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), contentDescription = null, tint = t.accent, modifier = Modifier.size(size * 0.56f))
    }
}

// ---- status ---------------------------------------------------------------------------------------

/** The path a connected device is reached by, in the words both apps use; null when there is none to name. */
@Composable
fun connectionPath(connection: DeviceConnection): String? = when (connection) {
    DeviceConnection.LOCAL -> stringResource(R.string.connection_local)
    DeviceConnection.AWAY -> stringResource(R.string.remote_path_direct)
    else -> null
}

private fun DeviceConnection.isConnected() =
    this == DeviceConnection.LOCAL || this == DeviceConnection.AWAY || this == DeviceConnection.CONNECTED

/** "Connected" / "Connecting…" / "Offline" / "Wants to pair", and its color. */
@Composable
fun statusOf(connection: DeviceConnection, wantsToPair: Boolean = false): Pair<String, Color> {
    val t = tokens
    return when {
        wantsToPair -> stringResource(R.string.connection_wants_to_pair) to t.amber
        connection.isConnected() -> stringResource(R.string.connection_connected) to t.mintText
        connection == DeviceConnection.CONNECTING -> stringResource(R.string.connection_connecting) to t.accent
        connection == DeviceConnection.UNAVAILABLE -> stringResource(R.string.connection_unavailable) to t.amber
        else -> stringResource(R.string.connection_offline) to t.textDim
    }
}

/** The "● Connected" pill: the status color's dot and text on its 12% tint. */
@Composable
fun StatusPill(connection: DeviceConnection, modifier: Modifier = Modifier, wantsToPair: Boolean = false) {
    val (label, color) = statusOf(connection, wantsToPair)
    val tint by animateColorAsState(color, tween(DeskLinkMotion.BASE), label = "pill")
    Row(
        modifier
            .background(tint.copy(alpha = 0.12f), CircleShape)
            .padding(start = 10.dp, end = 12.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StatusDot(tint, size = 7.dp)
        Spacer(Modifier.width(6.dp))
        // Amber is 4.3:1 as light-theme text on its tint: the word stays in the text colour, the dot says amber.
        Text(label, style = MaterialTheme.typography.labelMedium, color = if (color == tokens.amber) tokens.text else tint)
    }
}

/** The mono status line of a device row: "● Connected · Local network · 82%". */
@Composable
fun MonoStatusLine(
    connection: DeviceConnection,
    meta: List<String>,
    modifier: Modifier = Modifier,
    wantsToPair: Boolean = false,
) {
    val (label, color) = statusOf(connection, wantsToPair)
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        StatusDot(color, size = 7.dp)
        Spacer(Modifier.width(7.dp))
        Text(
            (listOf(label) + meta).joinToString(" · "),
            style = DeskLinkType.mono,
            color = tokens.textDim,
            maxLines = 2,
        )
    }
}

@Composable
fun batteryText(percent: Int?, charging: Boolean): String? =
    percent?.let { stringResource(if (charging) R.string.battery_percent_charging else R.string.battery_percent, it) }

// ---- structure ------------------------------------------------------------------------------------

/** A section's title ("Shortcuts", "Just arrived"): 15 semibold in the dim text colour, 16 dp inset, with an optional accent text action ("All") at the end. A heading for TalkBack. */
@Composable
fun SectionHeader(title: String, modifier: Modifier = Modifier, action: @Composable RowScope.() -> Unit = {}) {
    Row(
        modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 4.dp)
            .heightIn(min = 24.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            title,
            style = DeskLinkType.section,
            color = tokens.textDim,
            modifier = Modifier
                .weight(1f)
                .semantics { heading() },
        )
        action()
    }
}

/** A small mono label chip: an agent's ">_", "CC", "CX". */
@Composable
fun LabelChip(text: String, modifier: Modifier = Modifier, onDark: Boolean = true) {
    val t = tokens
    Text(
        text,
        style = DeskLinkType.monoSmall,
        color = if (onDark) DarkTokens.textDim else t.textDim,
        modifier = modifier
            .background(if (onDark) Color.White.copy(alpha = 0.08f) else t.surface2, RoundedCornerShape(6.dp))
            .padding(horizontal = 6.dp, vertical = 2.dp),
    )
}

/** The detail pane's hint when nothing is picked: one dim line, no icon or button (the list beside it carries the full empty state). */
@Composable
fun QuietHint(title: String, body: String, modifier: Modifier = Modifier) {
    androidx.compose.material3.Text(
        body, style = org.desklink.mobile.ui.compose.DeskLinkType.body, color = org.desklink.mobile.ui.compose.tokens.textDim,
        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        modifier = modifier.padding(horizontal = 32.dp).semantics { this.contentDescription = "$title. $body" },
    )
}

/** Empty and error states: an icon on a tonal circle, a 17/600 title, a dim line, one action. */
@Composable
fun EmptyState(
    @DrawableRes icon: Int,
    title: String,
    body: String,
    modifier: Modifier = Modifier,
    action: @Composable () -> Unit = {},
) {
    Column(
        modifier
            .fillMaxWidth()
            // Less air at large text, so the words are not pushed under a floating button.
            .padding(horizontal = 32.dp, vertical = if (androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE) 12.dp else 40.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        // A rounded-square tile in the accent's tone that drifts up and down by 6 dp every 4 s (still under reduced motion), then a serif title.
        val t = tokens
        // An empty page wears its feature's colour, as its shortcut on Home does.
        val (ink, tile) = when (icon) {
            R.drawable.sym_terminal -> t.hueTint(IconHues.terminals)
            R.drawable.sym_edit_note -> t.hueTint(IconHues.notes)
            R.drawable.sym_content_paste -> t.hueTint(IconHues.clipboard)
            else -> org.desklink.mobile.ui.compose.HueTint(t.accentText, t.accentContainer)
        }
        val reduced = rememberReducedMotion()
        // Bobs twice and rests: an endless float recomposed the whole empty state on every frame while nothing happened.
        val drift = remember { androidx.compose.animation.core.Animatable(0f) }
        androidx.compose.runtime.LaunchedEffect(reduced) {
            if (!reduced) drift.animateTo(1f, androidx.compose.animation.core.repeatable(4, tween(2000, easing = androidx.compose.animation.core.FastOutSlowInEasing), androidx.compose.animation.core.RepeatMode.Reverse))
            drift.snapTo(0f)
        }
        Box(
            Modifier.size(84.dp).graphicsLayer { translationY = -6.dp.toPx() * drift.value }.background(tile, RoundedCornerShape(28.dp)),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(icon), contentDescription = null, tint = ink, modifier = Modifier.size(38.dp)) }
        Spacer(Modifier.height(20.dp))
        Text(title, style = DeskLinkType.stateTitle.copy(fontFamily = org.desklink.mobile.ui.compose.SerifFamily, fontSize = 28.sp, lineHeight = 30.sp, fontWeight = FontWeight.Normal, letterSpacing = (-0.5).sp, lineBreak = LineBreak.Heading), textAlign = TextAlign.Center)
        Spacer(Modifier.height(6.dp))
        // Balanced lines: a centred text that ends on one lone word looks like a mistake.
        Text(body, style = MaterialTheme.typography.bodyMedium.copy(lineBreak = LineBreak.Heading), color = tokens.textDim, textAlign = TextAlign.Center)
        Spacer(Modifier.height(20.dp))
        action()
    }
}

/** A soft moving sheen for loading placeholders, drawn to the edges: clip it to the placeholder's shape; still when the system turns animations off. Moves in the draw phase only. */
fun Modifier.shimmer(): Modifier = composed {
    val t = tokens
    // Still when "Remove animations" (animator duration scale 0) is on.
    if (rememberReducedMotion()) return@composed background(t.fill)
    val transition = rememberInfiniteTransition(label = "shimmer")
    val x = transition.animateFloat(-1f, 2f, infiniteRepeatable(tween(1400, easing = LinearEasing)), label = "x")
    drawBehind {
        val p = x.value
        drawRect(Brush.linearGradient(listOf(t.fill, t.hairline, t.fill), start = Offset(p * 900f - 300f, 0f), end = Offset(p * 900f, 300f)))
    }
}
