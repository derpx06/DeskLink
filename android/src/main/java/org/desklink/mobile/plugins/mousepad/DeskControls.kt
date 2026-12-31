/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.mousepad

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.screen.ScreenDisplay
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.ltrRun
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.TextAndTrailing
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.pressable
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.wrapContentHeight

/** How a touch on the desk's picture acts. */
enum class ControlMode {
    /** Directly where it lands. */
    Touch,

    /** Moves the desk's pointer like a laptop's trackpad. */
    Trackpad,

    /** Watch only: nothing is sent to the desk. */
    View,
}

/** The mouse buttons, keyboard and Super key work exactly when the computer has granted control and the view is not watch-only. */
fun controlInputEnabled(controlGranted: Boolean, mode: ControlMode): Boolean =
    controlGranted && mode != ControlMode.View

/**
 * The colours of the always-dark remote screen. All of them come from the dark tokens (the high-contrast dark set when the
 * theme carries it), so nothing here is tuned by hand: a bar over the picture is the page colour at 90 %, a button the raised
 * surface, the selected one the tonal container, End the red on its own tint, the notice the raised surface with the amber icon.
 */
@Immutable
internal class ChromeColors(t: DeskLinkColors) {
    val bar = t.bg.copy(alpha = 0.9f)
    val edge = t.hairline
    val ink = t.text
    val dim = t.textDim
    val off = t.text.copy(alpha = 0.45f)
    val button = t.surface2
    val well = t.surface
    val selected = t.accentContainer
    val onSelected = t.onAccentContainer
    val live = t.mint
    /** The Extend indicator: the live green at low strength, so it reads as "on" without a second colour. */
    val extendTint = t.mint.copy(alpha = 0.16f)
    // Solid, never see-through: the desk's screen behind it can be any colour, red included. The light theme's red is too pale on its own tint.
    val endFill = t.red.copy(alpha = 0.16f).compositeOver(t.bg)
    val endInk = if (t.isDark) t.red else t.redFill
    val notice = t.surface2
    val noticeIcon = t.amber
    val action = t.accentText
    val key = t.surface2
    val keyEdge = t.hairlineStrong
}

@Composable
internal fun chrome(): ChromeColors {
    val t = tokens
    return remember(t) { ChromeColors(t) }
}

private val ButtonShape = RoundedCornerShape(12.dp)
private val BarShape = RoundedCornerShape(24.dp)

/**
 * The desk screen's flat bars over the picture: back, name and latency top left; End top right; the notice while the
 * computer has not allowed control; and the mode, clicks and keyboard at the bottom, with [keys] above them while the
 * keyboard is up. Every control is 48 dp to touch; what does not fit scrolls under a fading edge.
 */
@Composable
fun DeskControls(
    visible: Boolean,
    deviceName: String,
    rttMs: Long?,
    live: Boolean,
    controlEnabled: Boolean,
    mode: ControlMode,
    onMode: (ControlMode) -> Unit,
    onBack: () -> Unit,
    onEnd: () -> Unit,
    onLeft: () -> Unit,
    onRight: () -> Unit,
    onKeyboard: () -> Unit,
    onMore: () -> Unit,
    /** "Screen 2 of 3" while the computer shares more than one screen; tapping it shows the next. Null = one screen. */
    screenLabel: String? = null,
    onSwitchScreen: () -> Unit = {},
    /** Why control was refused (the desk's portal, a password), shown inside the notice. */
    reason: String? = null,
    /** The strip is shown (not dismissed, not timed out); it also vanishes by itself the moment control is granted. */
    noticeVisible: Boolean = true,
    onDismissNotice: () -> Unit = {},
    /** Set once the computer has refused: asks it to share again (its permission prompt comes back). */
    onAllowControl: (() -> Unit)? = null,
    /** The action's name when the holder only needs Accessibility turned on ("Ask <peer> to turn it on"); null = "Ask again". */
    allowLabel: String? = null,
    /** Control is being asked for right now (not refused, declined, waiting for a password, or in View). */
    asking: Boolean = true,
    /** One-time line above the bottom bar saying what it is for. */
    hint: String? = null,
    /** F2: "mirror" or "extend", and switching between them (re-asks the desk). */
    display: String = ScreenDisplay.MIRROR,
    onDisplay: (String) -> Unit = {},
    /** The shared screen's owner cannot add a second display (a phone, a tablet, a computer that says so): Extend is greyed, saying where it is not available. */
    extendUnavailableOn: String? = null,
    /** The shared screen is a phone or tablet's: touch wording (Back, Home, Recents, no Touchpad, no Mirror/Extend) instead of a computer's mouse buttons. */
    touchHolder: Boolean = false,
    onBackKey: () -> Unit = {},
    onHome: () -> Unit = {},
    onRecents: () -> Unit = {},
    /** Turns a phone or tablet's picture a quarter (shown for a touch holder only). */
    onRotate: () -> Unit = {},
    /** Edge to edge (true) or the whole desktop (false), and flipping it. */
    fill: Boolean = false,
    onFill: () -> Unit = {},
    /** Whether the desk's sound plays here, and flipping it. */
    soundOn: Boolean = false,
    onSound: () -> Unit = {},
    keys: @Composable () -> Unit = {},
    /** The key row without the soft keyboard: shown, and flipping it. */
    keysShown: Boolean = false,
    onKeys: () -> Unit = {},
    /** Gets whether the bottom bar is too narrow for Fit and Sound: they then belong in the menu. */
    moreMenu: @Composable (compact: Boolean) -> Unit = {},
    /** Keep the chrome out of the camera cutout (landscape: the notch is a side edge); shots pass a notch. */
    safeInsets: WindowInsets = WindowInsets.displayCutout,
) {
    val c = chrome()
    val input = controlInputEnabled(controlEnabled, mode)
    // Narrower than the full tool row (about 600 dp): Fit and Sound move into More, and what is left scrolls with a fading edge.
    val compact = LocalConfiguration.current.screenWidthDp < COMPACT_BELOW_DP
    val endLabel = stringResource(R.string.active_session_end)
    // Large text: End shows its icon only (its name is still read), and the round trip is left out.
    val bigText = LocalDensity.current.fontScale >= 1.5f
    // The name has a row of its own on a narrow screen (a portrait phone) and at large text; beside Back only where there is room.
    val nameOwnRow = bigText || compact
    // Extend is a monitor of its own: touch where you mean, 1:1, no crop; so no trackpad or watch-only switch and no Fit.
    val extend = display == ScreenDisplay.EXTEND
    Box(Modifier.fillMaxSize().windowInsetsPadding(safeInsets)) {
        // One flat strip, only while something is missing: control not yet granted (or watch-only).
        // Granted, dismissed or timed out, it is gone; it never repeats for the same state.
        // With the controls showing it sits just above the toolbar (whose mode switch it is about); with them hidden, alone at the top centre.
        val showNotice = live && noticeVisible && (!controlEnabled || mode == ControlMode.View)
        val notice: @Composable (Modifier) -> Unit = { placed ->
            val refusedOrIdle = onAllowControl != null || !asking
            DeskNotice(
                headline = when {
                    controlEnabled -> stringResource(R.string.remote_view_only_hint)
                    refusedOrIdle -> stringResource(R.string.remote_control_view_only, deviceName)
                    else -> stringResource(R.string.remote_control_asking, deviceName)
                },
                reason = reason.takeIf { !controlEnabled },
                actionLabel = if (!controlEnabled && onAllowControl != null) (allowLabel ?: stringResource(R.string.remote_ask_again)) else null,
                onAction = { onAllowControl?.invoke() },
                dismissLabel = stringResource(R.string.remote_notice_dismiss),
                onDismiss = onDismissNotice,
                modifier = placed,
            )
        }
        if (showNotice && !visible) notice(Modifier.align(Alignment.TopCenter).padding(top = 8.dp))
        val still = rememberReducedMotion()
        AnimatedVisibility(
            visible = visible,
            modifier = Modifier.fillMaxSize(),
            enter = if (still) EnterTransition.None else fadeIn(),
            exit = if (still) ExitTransition.None else fadeOut(),
        ) {
            Box(Modifier.fillMaxSize().padding(12.dp)) {
                // One column: large text pushes Mirror/Extend down instead of overlapping, and End never covers the name.
                Column(Modifier.align(Alignment.TopStart).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        // Back, then the computer's name with its live dot and the round trip: one flat bar each.
                        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Bar { PillIcon(R.drawable.sym_arrow_back, stringResource(R.string.remote_close), onClick = onBack) }
                            if (!nameOwnRow) Bar(Modifier.weight(1f, fill = false)) { NameBar(deviceName, rttMs, live, extend, bigText = bigText) }
                        }
                        // End: the red on its own tint, as everywhere a session is live; 48 dp to touch.
                        val endSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
                        Box(
                            Modifier
                                .heightIn(min = 48.dp)
                                .clickable(interactionSource = endSource, indication = null, role = Role.Button, onClick = onEnd)
                                .semantics { contentDescription = endLabel },
                            contentAlignment = Alignment.Center,
                        ) {
                            Row(
                                Modifier.pressable(endSource, SegmentShape).heightIn(min = 44.dp).background(c.endFill, androidx.compose.foundation.shape.CircleShape).padding(horizontal = 16.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Icon(painterResource(R.drawable.sym_close), contentDescription = null, tint = c.endInk, modifier = Modifier.size(18.dp))
                                if (!bigText) Text(endLabel, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.SemiBold), color = c.endInk)
                            }
                        }
                    }
                    if (nameOwnRow) Bar(Modifier.fillMaxWidth()) { NameBar(deviceName, rttMs, live, extend, bigText = bigText) }
                    // F2: Mirror | Extend, under the name (a computer's shares only: a phone or tablet is only ever mirrored).
                    if (!touchHolder) Bar {
                        Row(Modifier.padding(horizontal = 6.dp).selectableGroup(), verticalAlignment = Alignment.CenterVertically) {
                            val context = LocalContext.current
                            listOf(ScreenDisplay.MIRROR to R.string.remote_display_mirror, ScreenDisplay.EXTEND to R.string.remote_display_extend).forEach { (value, label) ->
                                val selected = display == value
                                val unavailable = value == ScreenDisplay.EXTEND && extendUnavailableOn != null
                                val whyNot = if (unavailable) stringResource(R.string.remote_display_extend_unavailable, extendUnavailableOn.orEmpty()) else null
                                val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
                                Box(
                                    Modifier
                                        .heightIn(min = 48.dp)
                                        .selectable(selected = selected, interactionSource = source, indication = null, role = Role.RadioButton) {
                                            // A tap on the greyed half says why.
                                            if (whyNot != null) DeskToast.show(context, whyNot, true) else onDisplay(value)
                                        }
                                        .semantics { whyNot?.let { stateDescription = it; disabled() } },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        stringResource(label),
                                        style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        color = if (unavailable) c.off else if (selected) c.onSelected else c.ink,
                                        // 36 dp in the 48 dp bar: the pill sits 6 dp from the bar's edge on every side.
                                        modifier = Modifier
                                            .pressable(source, SegmentShape)
                                            .background(if (selected) c.selected else Color.Transparent, SegmentShape)
                                            .heightIn(min = 36.dp).wrapContentHeight()
                                            .padding(horizontal = 16.dp, vertical = 4.dp),
                                    )
                                }
                            }
                        }
                    }
                }
                Column(Modifier.align(Alignment.BottomCenter), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (showNotice) notice(Modifier)
                    keys()
                    hint?.let {
                        Text(it, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = c.ink, modifier = Modifier.background(c.bar, ButtonShape).padding(horizontal = 10.dp, vertical = 4.dp))
                    }
                    Bar {
                        val toolbarLabel = stringResource(if (touchHolder) R.string.remote_toolbar_label_touch else R.string.remote_toolbar_label, deviceName)
                        val rest: @Composable () -> Unit = {
                            if (touchHolder) {
                                // These map to the holder's Accessibility global actions (middleclick = Home, forwardclick = Recents, backclick = Back).
                                PillText(stringResource(R.string.remote_key_back), input, description = stringResource(R.string.remote_key_back_description, deviceName), onClick = onBackKey)
                                PillText(stringResource(R.string.remote_key_home), input, description = stringResource(R.string.remote_key_home_description, deviceName), onClick = onHome)
                                PillText(stringResource(R.string.remote_key_recents), input, description = stringResource(R.string.remote_key_recents_description, deviceName), onClick = onRecents)
                            } else {
                                PillText(stringResource(R.string.remote_left_click), input, description = stringResource(R.string.remote_left_click_description), onClick = onLeft)
                                PillText(stringResource(R.string.remote_right_click), input, description = stringResource(R.string.remote_right_click_description), onClick = onRight)
                            }
                            screenLabel?.let { PillText(it, true, description = stringResource(R.string.remote_switch_screen), onClick = onSwitchScreen) }
                            if (touchHolder) ToolChip(R.drawable.sym_rotate_right, stringResource(R.string.remote_rotate), onClick = onRotate)
                            ToolChip(R.drawable.sym_keyboard, stringResource(R.string.remote_key_keyboard), enabled = input, onClick = onKeyboard)
                            PillText(stringResource(R.string.remote_keys_toggle), input, selected = keysShown, mono = true, description = stringResource(R.string.remote_keys_toggle_description), onClick = onKeys)
                            if (!compact) {
                                // Switches with fixed names: a screen reader says "Desk sound, on", not a label that flips with the state.
                                if (!extend) ToolChip(R.drawable.sym_aspect_ratio, stringResource(R.string.remote_zoom_fill), selected = fill, toggle = true, onClick = onFill)
                                ToolChip(if (soundOn) R.drawable.sym_volume_up else R.drawable.sym_volume_mute, stringResource(R.string.remote_desk_sound), selected = soundOn, toggle = true, onClick = onSound)
                            }
                            Box {
                                ToolChip(R.drawable.sym_more_vert, stringResource(R.string.extra_options), onClick = onMore)
                                moreMenu(compact)
                            }
                        }
                        if (compact) {
                            // A narrow screen (a portrait phone, a split window): the mode switch has a row of its own and the tools wrap under it, so none hides behind a scroll.
                            Column(Modifier.padding(3.dp).semantics { contentDescription = toolbarLabel }, horizontalAlignment = Alignment.CenterHorizontally) {
                                if (!extend) ModeSwitch(mode, onMode, condensed = bigText, touchHolder = touchHolder)
                                @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
                                androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.Center, verticalArrangement = Arrangement.Center) { rest() }
                            }
                        } else {
                            val scroll = rememberScrollState()
                            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.edgeFade(scroll).horizontalScroll(scroll).padding(horizontal = 3.dp).semantics { contentDescription = toolbarLabel }) {
                                if (!extend) {
                                    Box(Modifier.padding(start = 6.dp)) { ModeSwitch(mode, onMode, condensed = false, touchHolder = touchHolder) }
                                    Box(Modifier.padding(horizontal = 4.dp).size(1.dp, 22.dp).background(c.edge))
                                }
                                rest()
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The name, live dot and round trip. The name may take two lines but is never cut; at large text it has a row of its own and the round trip is left out. */
@Composable
private fun NameBar(deviceName: String, rttMs: Long?, live: Boolean, extend: Boolean, bigText: Boolean) {
    val c = chrome()
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.heightIn(min = 48.dp).padding(horizontal = 14.dp),
    ) {
        Box(Modifier.size(8.dp).background(if (live) c.live else c.ink.copy(alpha = 0.45f), CircleShape))
        if (extend) ExtendTag()
        if (live && !extend) Text(stringResource(R.string.remote_live_badge), style = org.desklink.mobile.ui.compose.DeskLinkType.micro.copy(fontWeight = FontWeight.Bold), color = c.live, maxLines = 1, softWrap = false)
        // The name is never cut: it takes two lines where it must (a hyphenated name breaks at its hyphen).
        Text(deviceName, style = org.desklink.mobile.ui.compose.DeskLinkType.meta.copy(fontFamily = org.desklink.mobile.ui.compose.screen.tabs.TabFonts.serif, fontWeight = FontWeight.Normal, fontSize = 18.sp, lineHeight = 22.sp), maxLines = 2, modifier = Modifier.weight(1f, fill = false))
        if (!bigText) {
            rttMs?.let {
                Text(ltrRun(stringResource(R.string.home_meta_rtt, it.toInt())), style = org.desklink.mobile.ui.compose.DeskLinkType.micro.copy(fontFamily = org.desklink.mobile.ui.compose.screen.tabs.TabFonts.mono, letterSpacing = 1.sp), color = c.dim, maxLines = 1, softWrap = false)
            }
        }
    }
}

/**
 * On one of Windows' own screens (the lock screen, a permission prompt), and only there: full control's helper said so itself, under
 * the seal, so a drawing of such a screen never has it (docs/FULL-CONTROL.md). It stays when the bars go.
 */
@Composable
internal fun WindowsScreenMark(modifier: Modifier = Modifier) {
    val c = chrome()
    Row(
        modifier
            .windowInsetsPadding(WindowInsets.displayCutout)
            .padding(top = 68.dp)
            .background(c.notice, BarShape)
            .border(1.dp, c.edge, BarShape)
            .padding(horizontal = 12.dp, vertical = 6.dp)
            .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.sym_shield), contentDescription = null, tint = c.noticeIcon, modifier = Modifier.size(18.dp))
        Text(stringResource(R.string.full_control_windows_screen), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = c.ink)
    }
}

/**
 * The flat notice over the picture: what is missing (a headline), why (the computer's own words, at most two lines), one action
 * (Ask again, only when asking again can change something) and a dismiss. A polite live region, so it is read when it appears.
 */
@Composable
internal fun DeskNotice(
    headline: String,
    reason: String?,
    actionLabel: String?,
    onAction: () -> Unit,
    dismissLabel: String,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = chrome()
    val tall = LocalConfiguration.current.screenHeightDp >= 480
    val bigText = LocalDensity.current.fontScale >= 1.5f
    Row(
        modifier
            .background(c.notice, BarShape)
            .border(1.dp, c.edge, BarShape)
            .padding(start = 12.dp, end = 4.dp)
            .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(R.drawable.sym_front_hand), contentDescription = null, tint = c.noticeIcon, modifier = Modifier.size(18.dp))
        val words: @Composable () -> Unit = {
            Column(Modifier.padding(vertical = 8.dp)) {
                Text(headline, style = org.desklink.mobile.ui.compose.DeskLinkType.meta.copy(fontWeight = FontWeight.SemiBold), color = c.ink)
                reason?.takeIf(String::isNotBlank)?.let {
                    // The computer's own words, whole where the screen is tall; on a short one (a phone on its side) two lines, so the picture stays in view.
                    Text(it, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = c.dim, maxLines = if (tall) 5 else 2, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        val action: @Composable () -> Unit = {
            if (actionLabel != null) {
                Box(Modifier.heightIn(min = 48.dp).clip(SegmentShape).clickable(role = Role.Button, onClick = onAction), contentAlignment = Alignment.Center) {
                    Text(actionLabel, style = org.desklink.mobile.ui.compose.DeskLinkType.meta.copy(fontWeight = FontWeight.SemiBold), color = c.action, modifier = Modifier.padding(horizontal = 8.dp))
                }
            }
        }
        if (bigText) {
            // Large text: the words take the width and the action goes under them, at the end.
            Column(Modifier.weight(1f, fill = false).widthIn(max = 380.dp), horizontalAlignment = Alignment.End) {
                Box(Modifier.fillMaxWidth()) { words() }
                action()
            }
        } else {
            // Measured: the action goes under the words when beside them a word would break.
            TextAndTrailing(Modifier.weight(1f, fill = false).widthIn(max = 380.dp), keepWordsWhole = true, text = words, trailing = { action() })
        }
        IconButton(onClick = onDismiss, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_close), contentDescription = dismissLabel, tint = c.dim, modifier = Modifier.size(16.dp))
        }
    }
}

/** What is going on before the picture shows (or beside it), as one flat strip: a polite live region. */
@Composable
internal fun StageStrip(text: String, modifier: Modifier = Modifier) {
    Bar(modifier) {
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            color = chrome().ink,
            maxLines = 3,
            modifier = Modifier
                .padding(horizontal = 16.dp, vertical = 12.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}

/** "Extend" in the name bar: the second display is on. A label, not a control. */
@Composable
private fun ExtendTag() {
    val c = chrome()
    Row(
        Modifier.background(c.extendTint, SegmentShape).padding(horizontal = 8.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(painterResource(R.drawable.sym_desktop_windows), contentDescription = null, tint = c.live, modifier = Modifier.size(14.dp))
        Text(stringResource(R.string.remote_display_extend), style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall.copy(fontWeight = FontWeight.Bold), color = c.live, maxLines = 1, softWrap = false)
    }
}

private val SegmentShape = androidx.compose.foundation.shape.CircleShape

/** A flat bar over the picture: the page colour at 90 % with a hairline, so it reads on any desktop. */
@Composable
internal fun Bar(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val c = chrome()
    Surface(
        shape = BarShape,
        color = c.bar,
        contentColor = c.ink,
        border = BorderStroke(1.dp, c.edge),
        modifier = modifier,
        content = content,
    )
}

/** A text control inside a bar: a 12 dp tonal button, 36 dp to see, 48 dp to touch. */
@Composable
internal fun PillText(
    label: String,
    enabled: Boolean,
    selected: Boolean = false,
    mono: Boolean = false,
    description: String? = null,
    onClick: () -> Unit,
) {
    val c = chrome()
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Box(
        Modifier
            .heightIn(min = 48.dp)
            .widthIn(min = 48.dp)
            .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 2.dp)
            .semantics {
                this.selected = selected
                description?.let { contentDescription = it }
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            fontSize = if (mono) 12.sp else 13.sp,
            fontWeight = if (mono) FontWeight.Bold else FontWeight.SemiBold,
            fontFamily = if (mono) MonoFamily else null,
            color = when {
                selected -> c.onSelected
                enabled -> c.ink
                else -> c.off
            },
            maxLines = 1,
            modifier = Modifier
                .pressable(source, ButtonShape)
                .heightIn(min = 36.dp)
                .background(if (selected) c.selected else c.button, ButtonShape)
                .padding(horizontal = 14.dp, vertical = 6.dp),
        )
    }
}

/** A key cap of the keyboard row: a 40 dp 12 dp-rounded key on the raised surface with an edge, 48 dp to touch. A [label] or an [icon]. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
internal fun KeyCap(
    label: String?,
    description: String?,
    enabled: Boolean,
    @DrawableRes icon: Int? = null,
    selected: Boolean = false,
    /** Held until tapped again: drawn with a heavy edge, and said so to a screen reader. */
    locked: Boolean = false,
    /** What the tap/hold does, spoken after the key's name ("on for the next key" / "locked"). */
    state: String? = null,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val c = chrome()
    val ink = if (selected || locked) c.onSelected else if (enabled) c.ink else c.off
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Box(
        Modifier
            .heightIn(min = 48.dp)
            .widthIn(min = 48.dp)
            .combinedClickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onLongClick = onLongClick, onClick = onClick)
            .semantics {
                this.selected = selected || locked
                description?.let { contentDescription = it }
                state?.let { stateDescription = it }
            },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .pressable(source, ButtonShape)
                .heightIn(min = 40.dp)
                .widthIn(min = 44.dp)
                .background(if (selected || locked) c.selected else c.key, ButtonShape)
                .border(if (locked) 2.5.dp else 1.dp, if (locked) c.onSelected else c.keyEdge, ButtonShape)
                .padding(horizontal = 10.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (label != null) Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall.copy(fontFamily = org.desklink.mobile.ui.compose.MonoFamily, fontWeight = FontWeight.Bold), color = ink, maxLines = 1)
            if (icon != null) Icon(painterResource(icon), contentDescription = null, tint = ink, modifier = Modifier.size(18.dp))
        }
    }
}

/** An icon button (a 36 dp 12 dp-rounded tonal square, 48 dp to touch): selected is the tonal container, like the mode switch. A [toggle] is a switch with a fixed [description]. */
@Composable
internal fun ToolChip(@DrawableRes icon: Int, description: String, enabled: Boolean = true, selected: Boolean = false, toggle: Boolean = false, onClick: () -> Unit) {
    val c = chrome()
    val base = Modifier.size(48.dp)
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Box(
        (if (toggle) base.toggleable(value = selected, interactionSource = source, indication = null, enabled = enabled, role = Role.Switch) { onClick() }
        else base.clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick).semantics { this.selected = selected })
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.pressable(source, SegmentShape).size(36.dp).background(if (selected) c.selected else c.button, androidx.compose.foundation.shape.CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = if (selected) c.onSelected else if (enabled) c.ink else c.off, modifier = Modifier.size(20.dp))
        }
    }
}

/** The keys a phone keyboard lacks. F1..F12 are `FUNCTION[n-1]`. */
enum class DeskKey { ESCAPE, TAB, SUPER, LEFT, UP, DOWN, RIGHT, ENTER, BACKSPACE, DELETE, HOME, END, PAGE_UP, PAGE_DOWN, INSERT, PRINT, CAPS_LOCK, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12 }

/**
 * The key row over the picture: rounded caps (40 dp to see, 48 dp to touch), mono labels. Ctrl, Shift, Alt and Super
 * latch: a tap holds one for the next key, a long press or a quick second tap locks it until tapped again ([mods] holds
 * the state, [onMod] and [onModHold] change it). "Fn" swaps the row to F1-F12. It scrolls under a fading edge where it is
 * wider than the screen; [hint] is the one-line first-time explanation above it.
 */
@Composable
fun DeskKeyRow(
    enabled: Boolean,
    mods: StickyModifiers,
    onKey: (DeskKey) -> Unit,
    onMod: (Mod) -> Unit,
    onModHold: (Mod) -> Unit,
    modifier: Modifier = Modifier,
    /** A phone or tablet has no Super key. */
    showSuper: Boolean = true,
    hint: String? = null,
    /** The phone's clipboard typed at the computer, and a middle click; a row without them leaves them out. */
    onPaste: (() -> Unit)? = null,
    onMiddleClick: (() -> Unit)? = null,
) {
    val scroll = rememberScrollState()
    var fn by remember { mutableStateOf(false) }
    val c = chrome()
    @Composable
    fun mod(m: Mod, label: String, description: String?) {
        val latch = mods[m]
        KeyCap(
            if (latch == Latch.LOCKED) label.uppercase() else label, description, enabled,
            selected = latch == Latch.ONCE, locked = latch == Latch.LOCKED,
            state = when (latch) {
                Latch.OFF -> null
                Latch.ONCE -> stringResource(R.string.remote_mod_once)
                Latch.LOCKED -> stringResource(R.string.remote_mod_locked)
            },
            onLongClick = { onModHold(m) },
        ) { onMod(m) }
    }
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        if (hint != null) Text(hint, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = c.ink, modifier = Modifier.background(c.bar, ButtonShape).padding(horizontal = 10.dp, vertical = 4.dp))
        Row(
            modifier = modifier.edgeFade(scroll).horizontalScroll(scroll),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            mod(Mod.CTRL, "Ctrl", null)
            mod(Mod.SHIFT, "Shift", null)
            mod(Mod.ALT, "Alt", null)
            if (showSuper) mod(Mod.SUPER, "Super", stringResource(R.string.remote_key_super))
            KeyCap("Fn", stringResource(R.string.remote_key_fn), enabled, selected = fn) { fn = !fn }
            if (fn) {
                for (n in 1..12) KeyCap("F$n", null, enabled) { onKey(DeskKey.valueOf("F$n")) }
            } else {
                onPaste?.let { KeyCap("Paste", stringResource(R.string.remote_key_paste), enabled, onClick = it) }
                onMiddleClick?.let { KeyCap("Mid", stringResource(R.string.remote_key_middle_click), enabled, onClick = it) }
                KeyCap("Esc", null, enabled) { onKey(DeskKey.ESCAPE) }
                KeyCap("Tab", null, enabled) { onKey(DeskKey.TAB) }
                KeyCap("Enter", stringResource(R.string.remote_key_enter), enabled) { onKey(DeskKey.ENTER) }
                KeyCap("\u232b", stringResource(R.string.remote_key_backspace), enabled) { onKey(DeskKey.BACKSPACE) }
                KeyCap("Del", stringResource(R.string.remote_key_delete), enabled) { onKey(DeskKey.DELETE) }
                KeyCap(null, stringResource(R.string.terminal_key_left), enabled, R.drawable.sym_arrow_back) { onKey(DeskKey.LEFT) }
                KeyCap(null, stringResource(R.string.terminal_key_up), enabled, R.drawable.sym_arrow_upward) { onKey(DeskKey.UP) }
                KeyCap(null, stringResource(R.string.terminal_key_down), enabled, R.drawable.sym_arrow_downward) { onKey(DeskKey.DOWN) }
                KeyCap(null, stringResource(R.string.terminal_key_right), enabled, R.drawable.sym_arrow_forward) { onKey(DeskKey.RIGHT) }
                KeyCap("Home", null, enabled) { onKey(DeskKey.HOME) }
                KeyCap("End", null, enabled) { onKey(DeskKey.END) }
                KeyCap("PgUp", stringResource(R.string.remote_key_pgup), enabled) { onKey(DeskKey.PAGE_UP) }
                KeyCap("PgDn", stringResource(R.string.remote_key_pgdn), enabled) { onKey(DeskKey.PAGE_DOWN) }
                KeyCap("Ins", stringResource(R.string.remote_key_insert), enabled) { onKey(DeskKey.INSERT) }
                KeyCap("PrtSc", stringResource(R.string.remote_key_print), enabled) { onKey(DeskKey.PRINT) }
                KeyCap("Caps", stringResource(R.string.remote_key_caps), enabled) { onKey(DeskKey.CAPS_LOCK) }
            }
        }
    }
}

internal const val COMPACT_BELOW_DP = 600

/** Fades the edge a scroller continues past, so a clipped row reads as scrollable. */
internal fun Modifier.edgeFade(state: ScrollState, width: Dp = 20.dp): Modifier = this
    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        val w = width.toPx()
        if (state.canScrollBackward) drawRect(Brush.horizontalGradient(listOf(Color.Transparent, Color.Black), 0f, w), size = Size(w, size.height), blendMode = BlendMode.DstIn)
        if (state.canScrollForward) drawRect(Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), size.width - w, size.width), topLeft = Offset(size.width - w, 0f), size = Size(w, size.height), blendMode = BlendMode.DstIn)
    }

@Composable
internal fun PillIcon(@DrawableRes icon: Int, description: String, enabled: Boolean = true, onClick: () -> Unit) {
    val c = chrome()
    IconButton(
        onClick = onClick,
        enabled = enabled,
        colors = IconButtonDefaults.iconButtonColors(contentColor = c.ink, disabledContentColor = c.off),
        modifier = Modifier.size(48.dp),
    ) {
        Icon(painterResource(icon), contentDescription = description, modifier = Modifier.size(20.dp))
    }
}

/** Touchpad, Touch or View (nothing is sent), as one segmented control. */
@Composable
private fun ModeSwitch(mode: ControlMode, onMode: (ControlMode) -> Unit, condensed: Boolean = false, touchHolder: Boolean = false) {
    val c = chrome()
    val modes = listOf(
        Triple(ControlMode.Trackpad, R.string.remote_mode_trackpad, R.drawable.sym_touchpad_mouse),
        Triple(ControlMode.Touch, R.string.remote_mode_touch, R.drawable.sym_touch_app),
        Triple(ControlMode.View, R.string.remote_mode_view, R.drawable.sym_visibility),
    )
    // A touch screen has no pointer to steer: Touch or View only.
    val shown = if (touchHolder) modes.filter { it.first != ControlMode.Trackpad } else modes
    Row(
        Modifier
            // Drawn 4 dp in from the 48 dp touch height, so the bar's rounded end does not cut its corner.
            .drawBehind {
                val inset = 4.dp.toPx()
                drawRoundRect(c.well, Offset(0f, inset), Size(size.width, size.height - 2 * inset), CornerRadius(20.dp.toPx()))
            }
            .selectableGroup(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        shown.forEach { (m, label, icon) ->
            val selected = mode == m
            val modeName = stringResource(label)
            val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
            Box(
                Modifier
                    .heightIn(min = 48.dp).widthIn(min = 48.dp)
                    .selectable(selected = selected, interactionSource = source, indication = null, role = Role.RadioButton) { onMode(m) }
                    // Condensed (large text on a narrow screen): only the chosen mode keeps its word, the others their icon and a spoken name.
                    .then(if (condensed && !selected) Modifier.semantics { contentDescription = modeName } else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    Modifier
                        .padding(horizontal = 4.dp, vertical = 4.dp)
                        .pressable(source, SegmentShape)
                        .heightIn(min = 32.dp)
                        .background(if (selected) c.selected else Color.Transparent, SegmentShape)
                        .padding(start = 10.dp, end = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(painterResource(icon), contentDescription = null, tint = if (selected) c.onSelected else c.ink, modifier = Modifier.size(17.dp))
                    if (!condensed || selected) Text(modeName, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall.copy(fontWeight = FontWeight.SemiBold), color = if (selected) c.onSelected else c.ink, maxLines = 1)
                }
            }
        }
    }
}
