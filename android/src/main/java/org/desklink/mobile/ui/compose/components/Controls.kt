/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.ripple
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.foundation.progressSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.TextScale
import androidx.compose.ui.graphics.compositeOver
import org.desklink.mobile.ui.compose.LightTokens
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.pressable
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.tokens

// The design's small parts. Buttons and the icon button live in ui/compose/Buttons.kt, cards in DeskLinkComponents.kt,
// rows in ScreenParts.kt (GroupRow). Every tappable here is at least 48 dp to touch, whatever it looks like.

/** A status colour as a dot: mint connected, amber waiting, red failed, faint offline. The word beside it carries the meaning. */
@Composable
fun StatusDot(color: Color, modifier: Modifier = Modifier, size: Dp = 8.dp) {
    Box(modifier.size(size).background(color, CircleShape))
}

/**
 * Three-way switch between views of one screen (Notes / Snippets / Clipboard): a 56 dp glass track (48 dp
 * segments, 4 dp padding), the selected segment on a soft accent pill. The label scales with the system font up to 1.3 and
 * stays on one line, shrinking to fit its segment (down to 11 sp) rather than cutting a word ("Clipbo…").
 */
@Composable
fun SegmentedControl(options: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val haptics = rememberDeskHaptics()
    val ms = if (rememberReducedMotion()) 0 else DeskLinkMotion.BASE
    CappedFontScale(1.3f) {
        Row(
            modifier.fillMaxWidth().selectableGroup().glass(RoundedCornerShape(30.dp)).padding(4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            options.forEachIndexed { i, label ->
                val on = i == selected
                // The selected segment's fill, edge and word fade over 160 ms instead of snapping.
                // The soft pill of the bottom bar's current tab (an accent wash, no outline); high contrast keeps a plain edge.
                val fill by animateColorAsState(if (!on) Color.Transparent else if (t.isHighContrast) t.accentContainer else t.accent.copy(alpha = if (t.isDark) 0.28f else 0.18f), tween(ms), label = "segment-fill")
                val edge by animateColorAsState(if (on && t.isHighContrast) t.hairlineStrong else Color.Transparent, tween(ms), label = "segment-edge")
                val ink by animateColorAsState(if (on) (if (t.isHighContrast) t.onAccentContainer else t.text) else t.textDim, tween(ms), label = "segment-ink")
                Box(
                    Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(24.dp))
                        .background(fill)
                        .border(1.dp, edge, RoundedCornerShape(24.dp))
                        .selectable(selected = on, role = Role.Tab, onClick = { if (!on) haptics.perform(Haptic.TICK); onSelect(i) })
                        .padding(horizontal = 4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        label, fontWeight = if (on) FontWeight.Medium else FontWeight.Normal,
                        color = ink,
                        textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(minFontSize = 11.sp, maxFontSize = 15.sp, stepSize = 0.5.sp),
                    )
                }
            }
        }
    }
}

/** A filter ("All", "Images"): 32 dp (M3), outlined, a check and the tonal container once selected. Exactly one of a row is selected. */
@Composable
fun DeskFilterChip(label: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    // Every chip is a filled pill (a quiet tone when off, the accent when on): filled next to outlined read as two different controls.
    val shape = RoundedCornerShape(16.dp)
    val haptics = rememberDeskHaptics()
    val ms = if (rememberReducedMotion()) 0 else DeskLinkMotion.BASE
    val fill by animateColorAsState(if (selected) t.accentContainer else t.glass, tween(ms), label = "chip-fill")
    val edge = if (selected) Color.Transparent else t.hairline
    val source = remember { MutableInteractionSource() }
    Box(
        // The touch target is the node's own size, so the minimum goes inside the selectable, not around it.
        modifier.selectable(selected = selected, interactionSource = source, indication = null, role = Role.RadioButton, onClick = { if (!selected) haptics.perform(Haptic.TICK); onClick() }).minimumInteractiveComponentSize(),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .pressable(source, shape)
                .heightIn(min = 32.dp)
                .background(fill)
                .border(1.dp, edge, shape)
                .padding(start = if (selected) 8.dp else 12.dp, end = 12.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (selected) {
                Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.onAccentContainer, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
            }
            Text(label, style = DeskLinkType.label, color = if (selected) t.onAccentContainer else t.textDim, maxLines = 1)
        }
    }
}

/** A one-tap suggestion with a glyph ("Send a link"): the card colour with a hairline, 36 dp. */
@Composable
fun AssistChip(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, @DrawableRes icon: Int? = null) {
    val t = tokens
    val shape = RoundedCornerShape(18.dp)
    val source = remember { MutableInteractionSource() }
    Box(modifier.clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick).minimumInteractiveComponentSize(), contentAlignment = Alignment.Center) {
        Row(
            Modifier.pressable(source, shape).heightIn(min = 36.dp).background(t.surface).border(1.dp, t.hairlineStrong, shape).padding(start = if (icon != null) 10.dp else 14.dp, end = 14.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) {
                Icon(painterResource(icon), contentDescription = null, tint = t.accent, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
            }
            Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = t.text, maxLines = 1)
        }
    }
}

/** A glyph in a rounded square: file kinds, rows with a tinted icon. [container] and [content] default to the accent pair. */
@Composable
fun IconTile(
    @DrawableRes icon: Int,
    modifier: Modifier = Modifier,
    size: Dp = 44.dp,
    container: Color = tokens.accentContainer,
    content: Color = tokens.onAccentContainer,
    radius: Dp = 12.dp,
) {
    Box(modifier.size(size).background(container, RoundedCornerShape(radius)), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), contentDescription = null, tint = content, modifier = Modifier.size(size * 0.5f))
    }
}

/**
 * Home's quick action: a monochrome 24 dp glyph (in the dim text colour, in a 40 dp box) and a 12 sp label below, four to a row.
 * The label wraps (2-3 lines at a large font, which stops growing at 1.3 so a word is never split) and is never cut.
 * Disabled: the glyph at 38 % on the faint fill, the label in the dim text colour (never the whole tile faded).
 * [onDisabledClick] keeps a disabled tile tappable so it can say why.
 */
@Composable
fun QuickActionTile(
    @DrawableRes icon: Int,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onDisabledClick: (() -> Unit)? = null,
    /** The feature's hue ([FeatureHues]) for the glyph alone; the tile stays neutral. */
    hue: Color? = null,
) {
    val t = tokens
    val source = remember { MutableInteractionSource() }
    val haptics = rememberDeskHaptics()
    Column(
        modifier
            .pressScale(source)
            .clip(RoundedCornerShape(12.dp))
            .clickable(interactionSource = source, indication = ripple(), enabled = enabled || onDisabledClick != null, role = Role.Button) {
                if (enabled) onClick() else { haptics.perform(Haptic.FAILURE); onDisabledClick?.invoke() }
            }
            .heightIn(min = 48.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.size(44.dp).background(t.surface, CircleShape).border(1.dp, t.hairline, CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = if (enabled) (hue ?: t.textDim) else t.textFaint, modifier = Modifier.size(24.dp))
        }
        CappedFontScale(1.3f) {
            Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall.copy(fontSize = 11.sp, letterSpacing = (-0.1).sp), textAlign = TextAlign.Center, color = if (enabled) t.text else t.textDim)
        }
    }
}

/**
 * One of the three equal tonal buttons under Home's header (M3 filled tonal, radius 16): a 24 dp glyph over the label, centred,
 * 76 dp tall at least; [compact] (one under another) puts the glyph at the start of a 56 dp row (UI-REDESIGN 2.8.7).
 * [primary] uses the stronger container; one per row. A disabled tile says why in [hint], which stays at full strength
 * (only the glyph and the label go dim); [onDisabledClick] keeps it tappable so it can say it aloud too.
 */
@Composable
fun ActionTile(
    @DrawableRes icon: Int,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    primary: Boolean = false,
    enabled: Boolean = true,
    hint: String? = null,
    onDisabledClick: (() -> Unit)? = null,
    compact: Boolean = false,
) {
    val t = tokens
    val shape = DeskLinkShape.card
    val source = remember { MutableInteractionSource() }
    val haptics = rememberDeskHaptics()
    val strong = primary && enabled
    val fg = when {
        strong -> t.onPrimaryContainer
        enabled -> t.text
        else -> t.textDim
    }
    val box = modifier
            .pressScale(source)
            .heightIn(min = if (compact) 56.dp else 64.dp)
            .clip(shape)
            .background(if (strong) t.primaryContainer else t.surface2)
            .clickable(interactionSource = source, indication = ripple(), enabled = enabled || onDisabledClick != null, role = Role.Button) {
                if (enabled) onClick() else { haptics.perform(Haptic.FAILURE); onDisabledClick?.invoke() }
            }
            .padding(horizontal = 8.dp, vertical = 12.dp)
    val glyph = @Composable {
        Icon(
            painterResource(icon), contentDescription = null,
            tint = if (enabled) fg else t.textFaint,
            modifier = Modifier.size(24.dp),
        )
    }
    val words = @Composable {
        CappedFontScale(1.3f) {
            Column(horizontalAlignment = if (compact) Alignment.Start else Alignment.CenterHorizontally) {
                Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.label, color = fg, textAlign = if (compact) TextAlign.Start else TextAlign.Center)
                // Two lines at most: a long reason must not stretch the tile (a tap says it whole).
                if (hint != null) Text(hint, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = if (strong) t.onPrimaryContainer else t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = if (compact) TextAlign.Start else TextAlign.Center)
            }
        }
    }
    if (compact) {
        Row(box.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) { glyph(); words() }
    } else {
        // Glyph, then the word, always at the same height: a tile whose word wraps or has a hint must not move its neighbours' words.
        Column(box, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) { glyph(); words() }
    }
}

/** A linear progress bar: 6 dp, [progress] 0..1, the percentage belongs in the text next to it. */
@Composable
fun DeskProgressBar(progress: Float, modifier: Modifier = Modifier, color: Color = tokens.accent, track: Color = tokens.surface2) {
    val target = progress.coerceIn(0f, 1f)
    // Glides to each new value; still with "Remove animations".
    val p by androidx.compose.animation.core.animateFloatAsState(target, androidx.compose.animation.core.tween(if (rememberReducedMotion()) 0 else org.desklink.mobile.ui.compose.DeskLinkMotion.SLOW), label = "progress")
    Box(modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(track).progressSemantics(target)) {
        Box(Modifier.fillMaxWidth(p).height(6.dp).background(color, RoundedCornerShape(3.dp)))
    }
}

/** Whether a setup step (a permission) is done. */
enum class ChecklistState { Todo, Done }

/**
 * A row of a permission list (setup, the post-pairing checklist, Home's "Finish setting up", the guide): flat on the page, a 24 dp
 * glyph, a title and one line saying what it is for, and ONE control at the end: a 48 dp "Allow" button ([actionLabel]) while
 * it is to do, or the green "On" pill ([doneLabel], not a button) once done. Never a switch, so a list reads the same all
 * the way down. A hairline closes it unless it is the [last] row. TalkBack hears "Allow Camera, button".
 */
@Composable
fun ChecklistRow(
    @DrawableRes icon: Int,
    title: String,
    description: String,
    state: ChecklistState,
    actionLabel: String,
    doneLabel: String,
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
    last: Boolean = false,
) {
    val t = tokens
    val done = state == ChecklistState.Done
    val buttonLabel = if (done) doneLabel else actionLabel
    val large = androidx.compose.ui.platform.LocalDensity.current.fontScale > TextScale.CROWDED + 0.15f
    // 48 dp to touch, 36 dp to look at; the "On" pill is a state, so it is not a button at all unless it still does something.
    val source = remember { MutableInteractionSource() }
    val control: @Composable () -> Unit = {
        Box(
            Modifier
                .heightIn(min = 48.dp)
                .widthIn(min = 64.dp)
                .then(if (onClick != null) Modifier.clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick) else Modifier)
                .semantics(mergeDescendants = true) { contentDescription = "$buttonLabel $title" },
            contentAlignment = Alignment.Center,
        ) {
            Row(
                Modifier
                    .pressable(source, DeskLinkShape.stadium)
                    .heightIn(min = 36.dp)
                    .widthIn(min = 64.dp)
                    .background(androidx.compose.animation.animateColorAsState(if (done) t.mint.copy(alpha = 0.16f).compositeOver(t.bg) else t.accent, androidx.compose.animation.core.tween(if (org.desklink.mobile.ui.compose.LocalReducedMotion.current) 0 else 300), label = "allowFill").value)
                    .padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                if (done) {
                    AnimatedCheck(true, size = 18.dp, disc = Color.Transparent)
                    Spacer(Modifier.width(6.dp))
                }
                Text(buttonLabel, style = DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = if (done) t.mintText else t.onAccent)
            }
        }
    }
    val text: @Composable (Modifier) -> Unit = { m ->
        Column(m, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = DeskLinkType.rowTitle, color = t.text)
            Text(description, style = DeskLinkType.rowSummary, color = t.textDim)
        }
    }
    // At a large font, or with a long button ("Open settings") on a narrow phone, the control goes under the words, so a title keeps
    // the whole row's width and is not split mid-word.
    androidx.compose.foundation.layout.BoxWithConstraints(modifier.fillMaxWidth()) {
    val stacked = large || (maxWidth < 380.dp && buttonLabel.length > 9)
    Column(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 16.dp, top = 10.dp, bottom = 10.dp, end = 16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                if (!stacked) Icon(painterResource(icon), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                text(Modifier.weight(1f))
                if (!stacked) control()
            }
            if (stacked) Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) { control() }
        }
        if (!last) Box(Modifier.fillMaxWidth().padding(start = if (stacked) 16.dp else 56.dp, end = 16.dp).height(1.dp).background(t.hairline))
    }
    }
}

/** One line of a checklist note: a ring (a check once [done], struck through and dimmer). Draws in the colour of its container. */
@Composable
fun CheckItem(label: String, done: Boolean, onToggle: (Boolean) -> Unit, modifier: Modifier = Modifier, color: Color = tokens.onAccentContainer) {
    val haptics = rememberDeskHaptics()
    val ink by animateColorAsState(if (done) color.copy(alpha = 0.75f) else color, tween(if (rememberReducedMotion()) 0 else DeskLinkMotion.BASE), label = "check-ink")
    Row(
        modifier.fillMaxWidth().heightIn(min = 48.dp).clip(DeskLinkShape.small).toggleable(value = done, role = Role.Checkbox, onValueChange = { haptics.toggle(it); onToggle(it) }),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(20.dp), contentAlignment = Alignment.Center) {
            androidx.compose.animation.Crossfade(done, animationSpec = tween(if (rememberReducedMotion()) 0 else DeskLinkMotion.BASE), label = "check") { on ->
                Box(Modifier.size(20.dp), contentAlignment = Alignment.Center) {
                    if (on) Icon(painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = color, modifier = Modifier.size(20.dp))
                    else Box(Modifier.size(18.dp).border(2.dp, color.copy(alpha = 0.7f), CircleShape))
                }
            }
        }
        Text(
            label,
            style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary,
            color = ink,
            textDecoration = if (done) TextDecoration.LineThrough else null,
            modifier = Modifier.weight(1f),
        )
    }
}

/** The colour of a snackbar's action: the accent of the opposite theme, so it reads on the inverse surface. */
@Composable
fun snackbarActionColor(): Color = if (tokens.isDark) LightTokens.accentText else DarkTokens.accentText

/** The inverse snackbar: [message] in past tense, no full stop, and at most one action. */
@Composable
fun DeskSnackbar(message: String, modifier: Modifier = Modifier, actionLabel: String? = null, onAction: () -> Unit = {}) {
    val t = tokens
    Row(
        modifier
            .shadow(6.dp, DeskLinkShape.small)
            .background(t.inverse, DeskLinkShape.small)
            .semantics { liveRegion = LiveRegionMode.Polite }
            .padding(start = 16.dp, top = 6.dp, bottom = 6.dp, end = if (actionLabel != null) 6.dp else 16.dp)
            .heightIn(min = 36.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(message, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = t.onInverse, modifier = Modifier.weight(1f).padding(vertical = 8.dp), overflow = TextOverflow.Ellipsis, maxLines = 4)
        if (actionLabel != null) {
            Box(Modifier.heightIn(min = 48.dp).clip(DeskLinkShape.stadium).clickable(role = Role.Button, onClick = onAction).padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                Text(actionLabel, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = snackbarActionColor())
            }
        }
    }
}

/** A host that shows [SnackbarHostState] messages as [DeskSnackbar]s (place it 12 dp from the sides, above the bar). */
@Composable
fun DeskSnackbarHost(state: SnackbarHostState, modifier: Modifier = Modifier) {
    SnackbarHost(state, modifier) { data ->
        DeskSnackbar(data.visuals.message, actionLabel = data.visuals.actionLabel, onAction = { data.performAction() })
    }
}

/**
 * A message with an Undo. Only one is ever on screen: the snackbar still showing is dismissed first (its Undo is gone, not
 * queued behind the new one), so the Undo you can tap is always the newest message's, never an older deletion's.
 */
suspend fun SnackbarHostState.showUndo(message: String, actionLabel: String, undo: () -> Unit) {
    currentSnackbarData?.dismiss()
    val result = showSnackbar(message, actionLabel = actionLabel, duration = androidx.compose.material3.SnackbarDuration.Long)
    if (result == androidx.compose.material3.SnackbarResult.ActionPerformed) undo()
}
