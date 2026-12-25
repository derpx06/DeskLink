/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.home

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateIntAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.sp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.AtmosphereTone
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.BentoHeroCard
import org.desklink.mobile.ui.compose.components.hairlineInset
import org.desklink.mobile.ui.compose.components.BentoSmallCard
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.TextScale
import org.desklink.mobile.ui.compose.TrackAtmosphere
import org.desklink.mobile.ui.compose.components.ActionButton
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.DeviceHeader
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.FileTile
import org.desklink.mobile.ui.compose.components.FileTone
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.components.GreetingBar
import org.desklink.mobile.ui.compose.components.LaptopGlyph
import org.desklink.mobile.ui.compose.components.LinkGlyphState
import org.desklink.mobile.ui.compose.components.LiveBanner
import org.desklink.mobile.ui.compose.components.PillButton
import org.desklink.mobile.ui.compose.components.PillKind
import org.desklink.mobile.ui.compose.components.ShortcutItem
import org.desklink.mobile.ui.compose.components.TerminalPreviewBlock
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.linkGlyphState
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.transfers.rememberFilePreview
import org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset
import org.desklink.mobile.ui.compose.shell.isWide
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.WebRtcConnectionPath

/** From this width the page has two columns: the computer and what you can do on the left, what is going on on the right. */
private val TWO_COLUMNS = 720.dp

/** Home never stretches past this. */
private val HOME_MAX = 1280.dp

/** Under the greeting, inside the blurred top. */
private val HOME_TOP_GAP = 8.dp

private val Radius20 = RoundedCornerShape(20.dp)

/** The page's side margins (design `.pad` 12 dp; tablet `.tcols` 6 dp from the rail, 30 dp at the far edge). */
private fun pageStart(two: Boolean) = if (two) 6.dp else 12.dp
private fun pageEnd(two: Boolean) = if (two) 30.dp else 12.dp

@Composable
fun HomeScreen(state: HomeState, actions: HomeActions, finishSetup: (@Composable () -> Unit)? = null) {
    val t = tokens
    var sheet by rememberSaveable { mutableStateOf(false) }
    var linkDialog by rememberSaveable { mutableStateOf(false) }
    var soundSheet by rememberSaveable { mutableStateOf(false) }
    val notReady = notReadyMessage(state)
    val deskHaptics = org.desklink.mobile.ui.compose.components.rememberDeskHaptics()
    val gate = { action: () -> Unit ->
        if (HomeDerive.usable(state)) action() else {
            deskHaptics.perform(org.desklink.mobile.ui.compose.components.Haptic.FAILURE)
            actions.onUnavailable(notReady)
        }
    }
    // The Home tab's long-press asks for the computers sheet.
    androidx.compose.runtime.LaunchedEffect(actions.openComputersRequest) {
        if (actions.openComputersRequest > 0) {
            sheet = true
            actions.onComputersShown()
        }
    }

    var playerOpen by rememberSaveable { mutableStateOf(false) }
    // The player closes with its media: coming back later must not reopen it by itself.
    androidx.compose.runtime.LaunchedEffect(state.media == null) { if (state.media == null) playerOpen = false }
    // Where the chip's cover is, for the player to grow from.
    val cardArt = remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val quiet = linkGlyphState(state.connection, state.path) == LinkGlyphState.OFFLINE
    val rail = isWide()
    Box(Modifier.fillMaxSize()) {
        // No background here: the shell paints the page and its glow (which scrolls away with this column, see TrackAtmosphere).
        // Under the full player, a screen reader does not reach this page.
        val hidden = playerOpen && state.media != null
        BoxWithConstraints(Modifier.fillMaxSize().then(if (hidden) Modifier.clearAndSetSemantics {} else Modifier).safeContentHorizontal()) {
            val two = maxWidth >= TWO_COLUMNS
                        // Pull down looks for the computer again: the same action as "Try again" (a discovery refresh, nothing destructive).
            var refreshing by remember { mutableStateOf(false) }
            val haptics = org.desklink.mobile.ui.compose.components.rememberDeskHaptics()
            androidx.compose.runtime.LaunchedEffect(refreshing) {
                if (refreshing) {
                    delay(1200)
                    refreshing = false
                }
            }
            // The greeting, Search and the profile stay on top, as every other tab's title does: the page goes under them, blurred.
            org.desklink.mobile.ui.compose.components.FrostedTop(header = {
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
                    Box(Modifier.widthIn(max = HOME_MAX).padding(start = pageStart(two), end = pageEnd(two), top = if (two) 24.dp else 16.dp, bottom = HOME_TOP_GAP)) {
                        GreetingBar(onSearch = actions.onSearch, onProfile = { actions.onOpenSettings("device") }, showMark = !rail, modifier = Modifier.enter(0))
                    }
                }
            }) { top ->
            val pull = androidx.compose.material3.pulltorefresh.rememberPullToRefreshState()
            androidx.compose.material3.pulltorefresh.PullToRefreshBox(
                state = pull,
                indicator = {
                    androidx.compose.material3.pulltorefresh.PullToRefreshDefaults.Indicator(
                        state = pull, isRefreshing = refreshing, modifier = Modifier.align(Alignment.TopCenter).padding(top = top),
                    )
                },
                isRefreshing = refreshing,
                onRefresh = {
                    refreshing = true
                    haptics.perform(org.desklink.mobile.ui.compose.components.Haptic.TICK)
                    actions.onRetry()
                },
                modifier = Modifier.fillMaxSize(),
            ) {
                val scroll = rememberScrollState()
                TrackAtmosphere(scroll)
                Box(Modifier.fillMaxSize().verticalScroll(scroll), contentAlignment = Alignment.TopCenter) {
                    Column(
                        Modifier.widthIn(max = HOME_MAX).fillMaxWidth().padding(start = pageStart(two), end = pageEnd(two), top = top + (if (two) 26.dp else 32.dp) - HOME_TOP_GAP)
                            .padding(bottom = LocalFloatingBarInset.current + 24.dp),
                        verticalArrangement = Arrangement.spacedBy(if (two) 26.dp else org.desklink.mobile.ui.compose.components.pageGap(false)),
                    ) {
                        val setup: @Composable () -> Unit = {
                            if (state.serviceKeepsStopping) ServiceStoppingBanner(actions.onFixBackground, actions.onDismissBackground)
                            if (finishSetup != null) finishSetup() else if (state.notificationsOff) NotificationsNudge(actions.onTurnOnNotifications)
                            // One card for one permission: when the setup card is up its Accessibility row is the way in (the guided steps stay in Settings).
                            if (state.phone.glide.setupNeeded && finishSetup == null) GlideSetupCard(state.name, enabledInSettings = state.phone.glide.serviceListed)
                        }
                        val computer: @Composable () -> Unit = {
                            ComputerBlock(state, quiet, two, gate, actions, onSwitch = { sheet = true }, cardArt) { playerOpen = true }
                            HappeningNow(state, actions)
                        }
                        val shortcuts: @Composable () -> Unit = { Shortcuts(state, gate, actions, onSendLink = { linkDialog = true }, onSound = { soundSheet = true }, Modifier.enter(3)) }
                        val notesCard: @Composable () -> Unit = {
                            org.desklink.mobile.plugins.notes.NotesHomeCard(onOpenList = actions.onNotes, onOpenNote = actions.onNote, onNew = actions.onNewNote, limit = HomeDerive.RECENT_NOTES, modifier = Modifier.enter(4))
                        }
                        val arrived: @Composable () -> Unit = { JustArrived(state, actions, Modifier.enter(5)) }
                        val terminals: @Composable () -> Unit = { TerminalsBlock(state, actions, Modifier.enter(6)) }
                        val bucket: @Composable () -> Unit = {
                            org.desklink.mobile.plugins.folders.BucketHomeCard(state.deviceId, state.name, onOpen = actions.onBucket)
                            MirroredLine(state)
                        }
                        val going: @Composable () -> Unit = { notesCard(); arrived(); terminals(); bucket() }
                        if (two) {
                            // A bento: under the greeting, two balanced columns. The computer and what arrived on the left; the setup
                            // card, shortcuts, notes and terminals on the right, so the first screen is never one tall column with the rest half empty.
                            Row(horizontalArrangement = Arrangement.spacedBy(34.dp)) {
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(26.dp)) {
                                    computer()
                                    if (quiet) shortcuts()
                                    arrived(); bucket()
                                }
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(26.dp)) {
                                    setup()
                                    if (quiet) ThingsToCheck(state) else shortcuts()
                                    notesCard(); terminals()
                                }
                            }
                        } else {
                            setup(); computer(); shortcuts(); going()
                            if (quiet) ThingsToCheck(state)
                        }
                    }
                }
            }
            }
        }
        NowPlayingOverlay(state.media, actions, cardArt, playerOpen && state.media != null) { playerOpen = false }
    }

    if (sheet) ComputersSheet(state, onDismiss = { sheet = false }, actions)
    if (soundSheet) SoundSheet(state) { soundSheet = false }
    if (linkDialog) SendLinkDialog(onDismiss = { linkDialog = false }) { url -> linkDialog = false; actions.onSendLink(url) }
}

/** [org.desklink.mobile.ui.compose.screen.sound.SoundSheet] for the computer Home shows. */
@Composable
internal fun SoundSheet(state: HomeState, onDismiss: () -> Unit) = org.desklink.mobile.ui.compose.screen.sound.SoundSheet(
    state.deviceId, state.name, state.ready,
    desk = state.computers.firstOrNull { it.id == state.deviceId }?.let { org.desklink.mobile.plugins.permissions.PeerKind.of(it.kind) } != org.desklink.mobile.plugins.permissions.PeerKind.PHONE,
    mic = org.desklink.mobile.protocol.desklinkv9.Caps.MIC_NONE !in state.offers.lacks,
    onDismiss = onDismiss,
)

@Composable
private fun notReadyMessage(state: HomeState) = stringResource(
    when {
        state.updateNeeded -> R.string.home_update_deskLink
        else -> when (state.connection) {
            DeviceConnection.CONNECTING -> R.string.home_unavailable_connecting
            DeviceConnection.UNAVAILABLE -> R.string.home_unavailable_unreachable
            else -> R.string.home_unavailable_offline
        }
    },
    state.name,
)

@Composable
fun connectionShort(connection: DeviceConnection, path: WebRtcConnectionPath? = null): String = stringResource(connectionShortRes(connection, path))

/** "Relay" only when the link really goes through a relay (TURN); any other way over the internet is "Internet". */
fun connectionShortRes(connection: DeviceConnection, path: WebRtcConnectionPath? = null): Int = when (connection) {
    DeviceConnection.LOCAL -> R.string.home_short_wifi
    DeviceConnection.AWAY -> if (path == WebRtcConnectionPath.TURN) R.string.home_short_relay else R.string.home_short_internet
    DeviceConnection.CONNECTED -> R.string.connection_connected
    DeviceConnection.CONNECTING -> R.string.connection_connecting
    DeviceConnection.OFFLINE -> R.string.connection_offline
    DeviceConnection.UNAVAILABLE -> R.string.connection_unavailable
}

// ---- the connected computer ----------------------------------------------------------------------------

/**
 * The computer, with no card: a status line ("Connected · Wi-Fi · 33 ms"), its name, one summary line, the Now Playing chip (only
 * while something plays and the link is up) and the three buttons. Offline or unreachable, the chip gives way to the "Try again" notice.
 */
@Composable
private fun ComputerBlock(
    state: HomeState,
    quiet: Boolean,
    two: Boolean,
    gate: (() -> Unit) -> Unit,
    actions: HomeActions,
    onSwitch: () -> Unit,
    cardArt: androidx.compose.runtime.MutableState<androidx.compose.ui.geometry.Rect?>,
    onOpenPlayer: () -> Unit,
) {
    val t = tokens
    val reduced = rememberReducedMotion()
    val glyph = linkGlyphState(state.connection, state.path)
    val connecting = glyph == LinkGlyphState.CONNECTING
    val ready = state.ready
    // The round trip counts to its new value; the dot and the word cross-fade between Connected, Connecting and Can't connect.
    val rtt by animateIntAsState(state.rttMs ?: 0, tween(DeskLinkMotion.ms(DeskLinkMotion.NUMBER, reduced)), label = "rtt")
    val units = buildList {
        if (ready) {
            addAll(connectionShort(state.connection, state.path).split(" · ").drop(1))
            if ((glyph == LinkGlyphState.DIRECT || glyph == LinkGlyphState.RELAY) && state.rttMs != null) add(stringResource(R.string.home_meta_rtt, rtt))
            if (glyph == LinkGlyphState.RELAY) add(stringResource(R.string.home_meta_encrypted))
        }
    }
    val status = stringResource(
        when {
            ready -> R.string.connection_connected
            state.connection == DeviceConnection.CONNECTING -> R.string.connection_connecting
            state.connection == DeviceConnection.UNAVAILABLE -> R.string.connection_unavailable
            else -> R.string.connection_offline
        },
    )
    val targetColor = when {
        state.updateNeeded && ready -> t.amber
        ready -> t.mint
        connecting -> t.amber
        state.connection == DeviceConnection.UNAVAILABLE -> t.red
        else -> t.textDim
    }
    val statusColor by animateColorAsState(targetColor, tween(DeskLinkMotion.ms(DeskLinkMotion.CROSSFADE, reduced)), label = "status")
    val detail = when {
        state.updateNeeded && ready -> stringResource(R.string.home_update_deskLink, state.name)
        else -> units.joinToString(" · ").ifEmpty { null }
    }
    val summary = when {
        connecting -> stringResource(if (state.relayAvailable) R.string.home_trying_paths else R.string.home_looking_on_wifi, state.name)
        ready -> listOfNotNull(
            state.live.terminals.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.home_live_terminals, it, it) },
            stringResource(R.string.home_summary_clipboard).takeIf { state.clipboardOn },
        ).joinToString(" · ").replaceFirstChar(Char::uppercase).ifEmpty { null }
        else -> null
    }
    val spoken = stringResource(R.string.home_switch_computer, state.name, connectionShort(state.connection, state.path))
    androidx.compose.animation.Crossfade(state.name, animationSpec = tween(DeskLinkMotion.ms(DeskLinkMotion.CROSSFADE, reduced)), label = "computer", modifier = Modifier.enter(1)) { name ->
        DeviceHeader(
            name = name,
            status = status,
            statusColor = statusColor,
            detail = detail,
            summary = summary,
            wide = two,
            trailing = {
                // A labelled dropdown, not a bare monitor icon: "Computers" and a chevron say what it opens. At a large font only the chevron stays.
                val crowded = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.15f
                Box(
                    Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = spoken, onClick = onSwitch)
                        .semantics(mergeDescendants = true) { contentDescription = spoken },
                    contentAlignment = Alignment.Center,
                ) {
                    Row(
                        Modifier.height(34.dp).glass(CircleShape).padding(start = if (crowded) 8.dp else 14.dp, end = 8.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        if (!crowded) Text(stringResource(HomeDerive.deviceGroup(state).chip), style = DeskLinkType.chip, color = t.textDim, maxLines = 1)
                        Icon(painterResource(R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(20.dp))
                    }
                }
            },
        ) {
            if (quiet) Box(Modifier.padding(bottom = 13.dp)) { OfflineNotice(state, actions) }
            AnimatedVisibility(
                visible = state.media != null && ready,
                enter = if (reduced) fadeIn(tween(DeskLinkMotion.REDUCED_FADE)) else fadeIn(tween(DeskLinkMotion.ENTER)) + expandVertically(tween(DeskLinkMotion.ENTER)),
                exit = if (reduced) fadeOut(tween(DeskLinkMotion.REDUCED_FADE)) else fadeOut(tween(DeskLinkMotion.EXIT)) + shrinkVertically(tween(DeskLinkMotion.EXIT)),
            ) {
                // Kept through the exit so the chip does not blink out empty.
                val shown = remember { mutableStateOf(state.media) }
                state.media?.let { shown.value = it }
                shown.value?.let { Box(Modifier.padding(bottom = 13.dp)) { MediaCard(it, actions, cardArt, onOpenPlayer) } }
            }
            ActionButtons(state, gate, actions)
        }
    }
}

/**
 * The three things you came to do, equal buttons in one row (one under another once a word would not fit). Dimmed, never hidden,
 * when the computer cannot take it: a tap says what is missing.
 */
@Composable
private fun ActionButtons(state: HomeState, gate: (() -> Unit) -> Unit, actions: HomeActions) {
    val peer = HomeDerive.peerArgs(androidx.compose.ui.platform.LocalContext.current.resources, state)
    val labels = listOf(stringResource(R.string.home_screen_of, *peer), stringResource(R.string.home_send_files), stringResource(R.string.tab_terminals))
    @Composable
    fun button(action: String?, icon: Int, label: String, hue: Color, run: () -> Unit, m: Modifier) {
        val blocked = action?.let { HomeDerive.blocker(state, it) }
        ActionButton(
            icon, label, { if (action == PaletteModel.Action.OPEN_TERMINALS) run() else gate(run) }, m, hue = hue, enabled = blocked == null,
            onDisabledClick = { blocked?.let { b -> actions.onBlocked(action, label, b) } },
        )
    }
    val buttons: List<@Composable (Modifier) -> Unit> = listOf(
        { m -> button(PaletteModel.Action.DESK_SCREEN, R.drawable.sym_desktop_windows, labels[0], IconHues.computer, actions.onDeskScreen, m) },
        { m -> button(PaletteModel.Action.SEND_FILES, R.drawable.sym_upload_file, labels[1], IconHues.send, actions.onSendFiles, m) },
        // Terminals works with the computer away: it opens the tab, which keeps its own sessions.
        { m -> button(PaletteModel.Action.OPEN_TERMINALS, R.drawable.sym_terminal, labels[2], IconHues.terminals, actions.onTerminals, m) },
    )
    BoxWithConstraints(Modifier.enter(2)) {
        val word = longestWordDp(labels, DeskLinkType.label, maxFontScale = 1.3f)
        // The bento needs room for "Computer screen" and "Terminals" in its two columns: at the largest text the buttons stack, one per line.
        val huge = LocalDensity.current.fontScale > 1.3f
        if (huge || tilesAcross(maxWidth.value, 3, gap = 9f, fixed = ACTION_BUTTON_PADDING, word = word) < 3) {
            Column(verticalArrangement = Arrangement.spacedBy(9.dp)) { buttons.forEach { it(Modifier.fillMaxWidth()) } }
        } else {
            // The bento: Computer screen as the one large accent card, Send files and Terminals as two small ones beside it.
            val blockedOf = { a: String -> HomeDerive.blocker(state, a) }
            Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                BentoHeroCard(
                    R.drawable.sym_desktop_windows, labels[0], stringResource(R.string.home_screen_sub), { gate(actions.onDeskScreen) },
                    Modifier.weight(1.15f).fillMaxHeight(), enabled = blockedOf(PaletteModel.Action.DESK_SCREEN) == null,
                    onDisabledClick = { blockedOf(PaletteModel.Action.DESK_SCREEN)?.let { b -> actions.onBlocked(PaletteModel.Action.DESK_SCREEN, labels[0], b) } },
                )
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    BentoSmallCard(
                        R.drawable.sym_upload_file, labels[1], { gate(actions.onSendFiles) }, Modifier.weight(1f).fillMaxWidth(), hue = IconHues.send,
                        enabled = blockedOf(PaletteModel.Action.SEND_FILES) == null,
                        onDisabledClick = { blockedOf(PaletteModel.Action.SEND_FILES)?.let { b -> actions.onBlocked(PaletteModel.Action.SEND_FILES, labels[1], b) } },
                    )
                    BentoSmallCard(
                        R.drawable.sym_terminal, labels[2], actions.onTerminals, Modifier.weight(1f).fillMaxWidth(), hue = IconHues.terminals,
                        enabled = blockedOf(PaletteModel.Action.OPEN_TERMINALS) == null,
                        onDisabledClick = { blockedOf(PaletteModel.Action.OPEN_TERMINALS)?.let { b -> actions.onBlocked(PaletteModel.Action.OPEN_TERMINALS, labels[2], b) } },
                    )
                }
            }
        }
    }
}

/** An ActionButton's padding, both sides (dp): what of its width is not for words. */
private const val ACTION_BUTTON_PADDING = 16f

/**
 * How many of [count] tiles fit side by side in [width] dp, [gap] apart, when each spends [fixed] dp on padding and
 * glyph and must hold its longest word ([word] dp) whole; at least 1. Too few, and a name breaks inside a word
 * ("Termina / ls", F47).
 */
internal fun tilesAcross(width: Float, count: Int, gap: Float, fixed: Float, word: Float): Int =
    (count downTo 1).firstOrNull { n -> (width - gap * (n - 1)) / n - fixed >= word } ?: 1

/** The width in dp of the longest word of [labels] in [style], at the system font scale capped at [maxFontScale]. */
@Composable
private fun longestWordDp(labels: List<String>, style: TextStyle, maxFontScale: Float = Float.MAX_VALUE): Float {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = LocalDensity.current
    // As Text draws it: the theme's style (its letter spacing) under the given size and weight.
    val drawn = androidx.compose.material3.LocalTextStyle.current.merge(style)
    return remember(labels, drawn, density, maxFontScale) {
        val capped = androidx.compose.ui.unit.Density(density.density, minOf(density.fontScale, maxFontScale))
        labels.flatMap { it.split(' ') }.maxOfOrNull { word ->
            measurer.measure(word, drawn, softWrap = false, maxLines = 1, density = capped).size.width / density.density
        } ?: 0f
    }
}

// ---- offline ------------------------------------------------------------------------------------------

/** The computer cannot be reached: what to expect, and the one button. The status line above says which state it is in. */
@Composable
private fun OfflineNotice(state: HomeState, actions: HomeActions) {
    val t = tokens
    val body = stringResource(if (state.connection == DeviceConnection.UNAVAILABLE) R.string.home_unavailable_unreachable else R.string.home_offline_body, state.name)
    val card = androidx.compose.foundation.shape.RoundedCornerShape(28.dp)
    Column(
        Modifier.fillMaxWidth().clip(card).background(t.surface).hairlineInset(card).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            stringResource(R.string.home_offline_title, state.name),
            style = DeskLinkType.stateSerif, color = t.text,
        )
        Text(body, style = DeskLinkType.body, color = t.textDim)
        PillButton(stringResource(R.string.device_try_again), actions.onRetry, Modifier.fillMaxWidth(), icon = R.drawable.sym_refresh)
    }
}

private class Check(val title: String, val body: String, val action: String? = null, val onAction: () -> Unit = {})

/** Numbered things that are really worth a look, for this state: no guesses about networks the phone cannot know. */
@Composable
private fun ThingsToCheck(state: HomeState) {
    val checks = buildList {
        if (state.updateNeeded) add(Check(stringResource(R.string.home_check_update, state.name), stringResource(R.string.home_check_update_body, state.name)))
        add(Check(stringResource(R.string.home_check_awake, state.name), stringResource(R.string.home_check_awake_body)))
        add(Check(stringResource(R.string.home_check_wifi), stringResource(R.string.home_check_wifi_body, state.name)))
        // Information only, never a way to turn the relay on: that is BuildConfig.RELAY_ENABLED alone.
        if (org.desklink.mobile.BuildConfig.RELAY_ENABLED && state.relayAvailable) add(Check(stringResource(R.string.home_check_away), stringResource(R.string.home_check_away_relay_on)))
    }
    Column {
        HomeSection(stringResource(R.string.home_things_to_check))
        checks.forEachIndexed { i, check -> NumberedRow(i + 1, check) }
    }
}
@Composable
private fun NumberedRow(number: Int, check: Check) {
    val t = tokens
    val big = LocalDensity.current.fontScale > TextScale.LARGE
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.size(28.dp).background(t.surface2, CircleShape), contentAlignment = Alignment.Center) {
            Text(number.toString(), style = DeskLinkType.label.merge(DeskLinkType.tabular))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(check.title, style = DeskLinkType.rowTitle)
            Text(check.body, style = DeskLinkType.rowSummary, color = t.textDim)
            if (check.action != null && big) DeskTextButton(check.action, check.onAction, Modifier.padding(top = 4.dp))
        }
        if (check.action != null && !big) DeskTextButton(check.action, check.onAction)
    }
}


// ---- shortcuts ------------------------------------------------------------------------------------------

/**
 * A section title (15/600, dim) with an optional accent action at the end ("All", 12/600). The row is 20 dp tall as the design has it;
 * the action is a 48 dp target that reaches over the row's edges.
 */
@Composable
internal fun HomeSection(title: String, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}) {
    val t = tokens
    Row(
        modifier.fillMaxWidth().layout { measurable, constraints ->
            val p = measurable.measure(constraints)
            val h = 20.dp.roundToPx()
            layout(p.width, h) { p.place(0, (h - p.height) / 2) }
        },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, style = DeskLinkType.section, color = t.textDim, modifier = Modifier.weight(1f).semantics { heading() })
        if (action != null) {
            Box(Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = onAction), contentAlignment = Alignment.CenterEnd) {
                Text(action, style = DeskLinkType.sectionAction, color = t.accentText)
            }
        }
    }
}

/** Eight one-tap shortcuts, four to a row (two at a large font); "More" opens every action (Phone screen is there). */
@Composable
private fun Shortcuts(state: HomeState, gate: (() -> Unit) -> Unit, actions: HomeActions, onSendLink: () -> Unit, onSound: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val usable = HomeDerive.usable(state)
    class Q(val id: String, val icon: Int, val label: String, val hue: Color, val run: () -> Unit) { val blocked = HomeDerive.blocker(state, id) }
    val items = listOf(
        Q(PaletteModel.Action.SEND_CLIPBOARD, R.drawable.sym_content_paste, stringResource(R.string.home_tile_clipboard), IconHues.clipboard) { gate(actions.onSendClipboard) },
        Q(PaletteModel.Action.SEND_LINK, R.drawable.sym_link, stringResource(R.string.home_short_link), IconHues.link) { gate(onSendLink) },
        // Every sound the two can share, and calls (Notes has its own tab and card). The sheet itself says when there is no link.
        Q("action:sound", R.drawable.sym_volume_up, stringResource(R.string.sg_sound), IconHues.sound) { onSound() },
        // The Bucket lives on this phone: never blocked by the link.
        Q(PaletteModel.Action.OPEN_BUCKET, R.drawable.sym_inventory, stringResource(R.string.bucket_title), IconHues.bucket) { actions.onBucket() },
        // Dimmed while the desk has not allowed it (or the link is not Wi-Fi): a tap says why.
        Q(PaletteModel.Action.UNLOCK, R.drawable.ic_key, stringResource(R.string.home_short_unlock), IconHues.unlock) { gate(actions.onUnlockDesk) },
        Q(PaletteModel.Action.RING, R.drawable.sym_notifications_active, stringResource(R.string.home_short_ring), IconHues.ring) { gate(actions.onRing) },
        Q(PaletteModel.Action.LOCK, R.drawable.sym_lock, stringResource(R.string.home_short_lock), IconHues.lock) { gate(actions.onLock) },
        Q("action:all", R.drawable.sym_more_horiz, stringResource(R.string.home_short_more), IconHues.more) { actions.onAllActions() },
    )
    // Only what the grid cannot show itself: clipboard sharing being off.
    val clipboardLine = if (usable && state.offers.clipboard && !state.clipboardOn) stringResource(R.string.home_tile_clipboard_off) else null
    Column(modifier, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        HomeSection(stringResource(R.string.home_shortcuts), action = stringResource(R.string.home_all), onAction = actions.onAllActions)
        // Columns from the width the grid really gets: four while each tile keeps its room (and the text is not crowded), else two.
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val columns = quickColumns(maxWidth.value, LocalDensity.current.fontScale)
            Column(verticalArrangement = Arrangement.spacedBy(26.dp)) {
                items.chunked(columns).forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        row.forEach { q ->
                            ShortcutItem(
                                q.icon, q.label, q.run, Modifier.weight(1f), hue = q.hue, enabled = q.blocked == null,
                                onDisabledClick = { q.blocked?.let { actions.onBlocked(q.id, q.label, it) } },
                            )
                        }
                    }
                }
                clipboardLine?.let {
                    Text(it, style = DeskLinkType.metaSmall, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp))
                }
            }
        }
    }
}

/** How many shortcuts go side by side in [widthDp]: four while each keeps 68 dp and the text is not crowded, else two. */
internal fun quickColumns(widthDp: Float, fontScale: Float): Int = if (fontScale <= TextScale.CROWDED && widthDp / 4 >= 68f) 4 else 2

// ---- just arrived and terminals ----------------------------------------------------------------------------

/** "Just arrived": the newest files as three preview tiles (a real thumbnail when there is one). */
@Composable
private fun JustArrived(state: HomeState, actions: HomeActions, modifier: Modifier = Modifier) {
    val t = tokens
    Column(modifier, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        HomeSection(
            stringResource(R.string.home_just_arrived),
            action = if (state.recent.isNotEmpty()) stringResource(R.string.home_all_files) else null,
            onAction = actions.onOpenFiles,
        )
        if (state.recent.isEmpty()) {
            Text(stringResource(R.string.home_arrived_empty, state.name), style = DeskLinkType.body, color = t.textDim)
        } else {
            val per = if (LocalDensity.current.fontScale > TextScale.CROWDED) 2 else 3
            val tones = FileTone.entries
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                state.recent.withIndex().toList().chunked(per).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        row.forEach { (i, record) -> RecentTile(record, tones[i % tones.size], Modifier.weight(1f)) { actions.onOpenRecent(record) } }
                        repeat(per - row.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun RecentTile(record: TransferRecord, tone: FileTone, modifier: Modifier, onOpen: () -> Unit) {
    val sizePx = with(LocalDensity.current) { 160.dp.roundToPx() }
    val preview by rememberFilePreview(record, sizePx)
    val kind = org.desklink.mobile.ui.compose.screen.transfers.extensionBadge(record.name).ifEmpty { previewKind(record.mime, record.name).name.take(4) }
    val bitmap = preview.bitmap
    FileTile(
        name = record.name, meta = org.desklink.mobile.helpers.Sizes.iec(record.size), kind = kind, onClick = onOpen, modifier = modifier, tone = tone,
        preview = bitmap?.let { b -> { Image(b.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize()) } },
    )
}

/** The newest terminal as a dark block with its last lines; absent while there is none. */
@Composable
private fun TerminalsBlock(state: HomeState, actions: HomeActions, modifier: Modifier = Modifier) {
    val name = state.terminalNewest?.takeIf { state.terminalCount > 0 } ?: return
    Column(modifier, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        HomeSection(stringResource(R.string.tab_terminals))
        TerminalPreviewBlock(
            name = name,
            meta = pluralStringResource(R.plurals.home_terminals_count, state.terminalCount, state.terminalCount),
            lines = state.terminalLines.filter { it.isNotBlank() },
            onClick = actions.onTerminals,
        )
    }
}

/** "Notifications are off. Turn on": one glass line with an amber glyph, shown until Android has them. */
@Composable
private fun NotificationsNudge(onTurnOn: () -> Unit) {
    val t = tokens
    Row(
        Modifier.fillMaxWidth().glass(Radius20).padding(start = 16.dp, end = 6.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(painterResource(R.drawable.sym_notifications), contentDescription = null, tint = t.amber, modifier = Modifier.size(24.dp))
        // "Turn on" goes under the words when beside them "Notifications" would break.
        org.desklink.mobile.ui.compose.components.TextAndTrailing(
            Modifier.weight(1f),
            text = { Text(stringResource(R.string.home_notifications_off), style = DeskLinkType.body, color = t.text, modifier = Modifier.padding(vertical = 8.dp)) },
            trailing = { DeskTextButton(stringResource(R.string.home_notifications_turn_on), onTurnOn) },
        )
    }
}

// ---- happening now ------------------------------------------------------------------------------------

/** What is running between the phone and the computer at this moment (not the Now Playing chip, which sits under the name); absent when nothing is. */
@Composable
private fun HappeningNow(state: HomeState, actions: HomeActions) {
    val live = state.live.copy(terminals = 0) // open terminals are already in the summary line under the name
    val any = live.any || state.terminalAttention || state.transfer != null
    if (!any) return
    // animateContentSize: a session starting or a transfer ending moves what is below it smoothly.
    Column(Modifier.fillMaxWidth().then(if (rememberReducedMotion()) Modifier else Modifier.animateContentSize()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (live.any) LiveStrip(live, HomeDerive.peerArgs(androidx.compose.ui.platform.LocalContext.current.resources, state)[1] as String, actions.onEndLive)
        if (state.terminalAttention) {
            LiveBanner(
                stringResource(R.string.home_terminal_needs), stringResource(R.string.home_open), actions.onTerminals,
                icon = R.drawable.sym_terminal, detail = stringResource(R.string.home_terminal_needs_detail),
            )
        }
        state.transfer?.let { TransferRow(it, actions) }
    }
}

/** The coral strip for live sessions: the first thing live is its title, the rest "Also live", and End always. */
@Composable
private fun LiveStrip(live: LiveSessions, peer: String, onEnd: () -> Unit) {
    val parts = buildList {
        if (live.screen) add(R.drawable.sym_desktop_windows to stringResource(R.string.home_live_screen_of, peer))
        if (live.terminals > 0) add(R.drawable.sym_terminal to pluralStringResource(R.plurals.home_live_terminals, live.terminals, live.terminals))
        if (live.phoneScreen) add(R.drawable.sym_mobile_screen_share to stringResource(R.string.home_live_phone_screen_of, peer))
        live.audio?.let { add(R.drawable.sym_mic to stringResource(if (it == "mic") R.string.home_live_mic_to else R.string.home_live_sound_to, peer)) }
        if (live.hearing) add(R.drawable.sym_volume_up to stringResource(R.string.home_live_hearing_from, peer))
        if (live.glide) add(R.drawable.sym_mouse to stringResource(R.string.home_live_glide))
    }
    val (icon, first) = parts.first()
    val rest = parts.drop(1).joinToString(", ") { it.second }
    LiveBanner(
        first.replaceFirstChar { it.uppercase() }, stringResource(R.string.active_session_end), onEnd,
        icon = icon, detail = rest.takeIf { it.isNotEmpty() }?.let { stringResource(R.string.home_live_also, it) },
    )
}

@Composable
private fun TransferRow(transfer: HomeTransfer, actions: HomeActions) {
    val t = tokens
    val shape = Radius20
    val canCancel = HomeDerive.canCancel(transfer)
    // At a large system font the Cancel button goes under the file, and the percentage under its name.
    val big = LocalDensity.current.fontScale > TextScale.LARGE
    val cancel: @Composable () -> Unit = {
        TextButton(onClick = actions.onCancelTransfer, modifier = Modifier.heightIn(min = 48.dp)) {
            Text(stringResource(R.string.cancel), color = t.accentText, style = DeskLinkType.label)
        }
    }
    val file: @Composable (Modifier) -> Unit = { modifier ->
        Row(
            modifier
                .clickable(role = Role.Button, onClick = actions.onOpenFiles)
                .semantics(mergeDescendants = true) {}
                .padding(start = 16.dp, top = 12.dp, bottom = 12.dp, end = if (canCancel && !big) 0.dp else 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Icon(painterResource(if (transfer.upload) R.drawable.sym_upload else R.drawable.sym_download), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                val name: @Composable (Modifier) -> Unit = { Text(transfer.name, style = DeskLinkType.label, maxLines = org.desklink.mobile.ui.compose.screen.transfers.nameLines(transfer.name), overflow = TextOverflow.MiddleEllipsis, modifier = it) }
                val label: @Composable () -> Unit = { Text(transfer.label, style = DeskLinkType.metaSmall.merge(DeskLinkType.tabular), color = t.textDim) }
                if (big) {
                    name(Modifier)
                    label()
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        name(Modifier.weight(1f))
                        label()
                    }
                }
                if (transfer.progress == null) {
                    LinearProgressIndicator(Modifier.fillMaxWidth().height(4.dp), color = t.accent, trackColor = t.fill, gapSize = 0.dp)
                } else {
                    // The bar glides to each new value instead of jumping by whole percents.
                    val shown by androidx.compose.animation.core.animateFloatAsState(transfer.progress, androidx.compose.animation.core.tween(if (rememberReducedMotion()) 0 else 300), label = "transfer-progress")
                    LinearProgressIndicator({ shown }, Modifier.fillMaxWidth().height(4.dp), color = t.accent, trackColor = t.fill, drawStopIndicator = {}, gapSize = 0.dp)
                }
            }
        }
    }
    if (big) {
        Column(Modifier.fillMaxWidth().glass(shape).clip(shape)) {
            file(Modifier.fillMaxWidth())
            if (canCancel) Box(Modifier.fillMaxWidth().padding(end = 8.dp), contentAlignment = Alignment.CenterEnd) { cancel() }
        }
    } else {
        Row(Modifier.fillMaxWidth().glass(shape).clip(shape), verticalAlignment = Alignment.CenterVertically) {
            file(Modifier.weight(1f))
            if (canCancel) cancel()
        }
    }
}

/** "Showing 3 notifications from arch-desk here": only while some of the computer's are in the shade. */
@Composable
private fun MirroredLine(state: HomeState) {
    if (!HomeDerive.showMirrored(state)) return
    val t = tokens
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(R.drawable.sym_notifications), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
        Text(
            pluralStringResource(R.plurals.home_mirrored, state.deskNotifications, state.deskNotifications, state.name),
            style = DeskLinkType.body, color = t.textDim,
        )
    }
}

// ---- the computers sheet ---------------------------------------------------------------------------------------

@Composable
private fun ComputersSheet(state: HomeState, onDismiss: () -> Unit, actions: HomeActions) {
    DeskBottomSheet(onDismiss) { ComputersContent(state, onDismiss, actions) }
}

/**
 * The sheet's rows, flat: "Your computers", one 64 dp row per computer (glyph, name, how it is reached, a check on the selected
 * one) and "Pair another computer" last. A screenshot test draws them without the window a real sheet lives in.
 */
@Composable
internal fun ComputersContent(state: HomeState, onDismiss: () -> Unit, actions: HomeActions) {
    org.desklink.mobile.ui.compose.screen.devices.ComputersSheetBody(
        title = stringResource(HomeDerive.deviceGroup(state).title),
        computers = state.computers,
        selectedId = state.deviceId,
        onSelect = { onDismiss(); actions.onSelectComputer(it) },
        onPairAnother = { onDismiss(); actions.onPairAnother() },
        onRemove = actions.onRemoveComputer?.let { remove -> { id: String -> onDismiss(); remove(id) } },
    )
}

/** A link to open on the computer: shared as `share.request` with `url`, like Android's share sheet. */
@Composable
internal fun SendLinkDialog(onDismiss: () -> Unit, onSend: (String) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    val url = normalizedUrl(text)
    DeskDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.home_send_link_title),
        // The dialog scrolls its body: at a large font size, or sideways with the keyboard up, the field stays reachable.
        text = {
            DeskTextField(
                value = text,
                onValueChange = { text = it.take(2048) },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                placeholder = "https://",
                name = stringResource(R.string.home_send_link_title),
                textStyle = DeskLinkType.body.copy(fontFamily = MonoFamily),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            )
        },
        confirm = DialogAction(stringResource(R.string.home_send), enabled = url != null) { url?.let(onSend) },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onDismiss() },
    )
}

/** "example.com/x" gains https://; anything that is still not an http(s) URL is refused. */
fun normalizedUrl(input: String): String? {
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.any(Char::isWhitespace)) return null
    val withScheme = if ("://" in trimmed) trimmed else "https://$trimmed"
    val uri = runCatching { java.net.URI(withScheme) }.getOrNull() ?: return null
    return withScheme.takeIf { uri.scheme in setOf("http", "https") && !uri.host.isNullOrEmpty() }
}
