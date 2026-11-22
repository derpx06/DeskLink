/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.home

import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskTextField
import androidx.annotation.DrawableRes
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import org.desklink.mobile.ui.compose.components.HeroCard
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.desklink.mobile.R
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.components.ActionTile
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.DeskProgressBar
import org.desklink.mobile.ui.compose.components.IconCircle
import org.desklink.mobile.ui.compose.components.LaptopGlyph
import org.desklink.mobile.ui.compose.components.LaptopIllustration
import org.desklink.mobile.ui.compose.components.LinkGlyphState
import org.desklink.mobile.ui.compose.components.LiveBanner
import org.desklink.mobile.ui.compose.components.QuickActionTile
import org.desklink.mobile.ui.compose.components.RowGroup
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.StatusDot
import org.desklink.mobile.ui.compose.components.linkGlyphState
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.components.rememberReducedMotion
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.transfers.extensionBadge
import org.desklink.mobile.ui.compose.screen.transfers.iconFor
import org.desklink.mobile.ui.compose.screen.transfers.kindColors
import org.desklink.mobile.ui.compose.screen.transfers.rememberFilePreview
import org.desklink.mobile.ui.compose.TextScale
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.WebRtcConnectionPath

/** From this width the screen has two columns: what you can do on the left, what is going on on the right. */
private val TWO_COLUMNS = 720.dp

/** Home never stretches past this: the two columns are 540 dp each at most. */
private val HOME_MAX = 1120.dp

/** The page's side inset: rows and section headers carry it themselves, cards and buttons take it from here. */
private val Inset = Modifier.padding(horizontal = 16.dp)

@Composable
fun HomeScreen(state: HomeState, actions: HomeActions, finishSetup: (@Composable () -> Unit)? = null) {
    val t = tokens
    var sheet by rememberSaveable { mutableStateOf(false) }
    var linkDialog by rememberSaveable { mutableStateOf(false) }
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
    val resources = androidx.compose.ui.platform.LocalResources.current
    // Where the card's artwork is, for the player to grow from.
    val cardArt = remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val quiet = linkGlyphState(state.connection, state.path) == LinkGlyphState.OFFLINE
    Box(Modifier.fillMaxSize()) {
        BoxWithConstraints(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal().statusBarsPadding()) {
            val two = maxWidth >= TWO_COLUMNS
            // Banners come before the columns, one quiet row each: "Background keeps stopping", then "Finish setting up", which
            // names the first permission missing. The one-line notifications nudge is for when that card is not there.
            val setup: @Composable () -> Unit = {
                if (state.serviceKeepsStopping) Box(Inset) { ServiceStoppingBanner(actions.onFixBackground, actions.onDismissBackground) }
                if (finishSetup != null) Box(Inset) { finishSetup() } else if (state.notificationsOff) NotificationsNudge(actions.onTurnOnNotifications)
            }
            // The focal card: the computer (name, how it is reached) and the three things you came to do, in one raised card.
            val hero: @Composable () -> Unit = {
                Box(Inset) { HeroCard(padding = androidx.compose.foundation.layout.PaddingValues(start = 8.dp, end = 8.dp, top = 10.dp, bottom = 12.dp)) { HomeHeader(state, onSwitch = { sheet = true }, onSearch = actions.onSearch); if (!quiet) ActionTiles(state, gate, actions) } }
            }
            val doing: @Composable () -> Unit = {
                hero()
                if (quiet) {
                    OfflineBody(state, actions)
                    ThingsToCheck(state)
                    StillWorksOffline(state, actions)
                } else {
                    QuickActions(state, gate, actions, onAll = actions.onAllActions, onSendLink = { linkDialog = true })
                    // Two columns: the phone's own notes and Bucket fill the left, so both columns end about together.
                    if (two) {
                        org.desklink.mobile.plugins.notes.NotesHomeCard(onOpenList = actions.onNotes, onOpenNote = actions.onNote, onNew = actions.onNewNote, limit = HomeDerive.RECENT_NOTES)
                        org.desklink.mobile.plugins.folders.BucketHomeCard(state.deviceId, state.name, onOpen = actions.onBucket)
                    }
                }
            }
            val going: @Composable () -> Unit = {
                HappeningNow(state, actions, cardArt) { playerOpen = true }
                Recently(state, actions)
                if (!two || quiet) {
                    org.desklink.mobile.plugins.notes.NotesHomeCard(onOpenList = actions.onNotes, onOpenNote = actions.onNote, onNew = actions.onNewNote, limit = HomeDerive.RECENT_NOTES)
                }
                MirroredLine(state)
                // Local-first: the Bucket shows whether or not the computer is there.
                if (!two || quiet) org.desklink.mobile.plugins.folders.BucketHomeCard(state.deviceId, state.name, onOpen = actions.onBucket)
            }
            // Pull down looks for the computer again: the same action as "Try again" (a discovery refresh, nothing destructive).
            var refreshing by remember { mutableStateOf(false) }
            val haptics = org.desklink.mobile.ui.compose.components.rememberDeskHaptics()
            androidx.compose.runtime.LaunchedEffect(refreshing) {
                if (refreshing) {
                    delay(1200)
                    refreshing = false
                }
            }
            androidx.compose.material3.pulltorefresh.PullToRefreshBox(
                isRefreshing = refreshing,
                onRefresh = {
                    refreshing = true
                    haptics.perform(org.desklink.mobile.ui.compose.components.Haptic.TICK)
                    actions.onRetry()
                },
                modifier = Modifier.fillMaxSize(),
            ) {
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier.widthIn(max = HOME_MAX).fillMaxWidth().padding(top = 16.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                setup()
                if (two) {
                    // Do on the left, what is going on on the right; each as tall as it is, tops aligned.
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) { doing() }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) { going() }
                    }
                } else {
                    // What is going on comes right after the hero when something is: it is what you opened the app to check or stop.
                    if (quiet) { doing(); going() } else { hero(); HappeningNow(state, actions, cardArt) { playerOpen = true }; QuickActions(state, gate, actions, onAll = actions.onAllActions, onSendLink = { linkDialog = true }); Recently(state, actions)
                        org.desklink.mobile.plugins.notes.NotesHomeCard(onOpenList = actions.onNotes, onOpenNote = actions.onNote, onNew = actions.onNewNote, limit = HomeDerive.RECENT_NOTES)
                        MirroredLine(state)
                        org.desklink.mobile.plugins.folders.BucketHomeCard(state.deviceId, state.name, onOpen = actions.onBucket)
                    }
                }
            }
            }
            }
        }
        NowPlayingOverlay(state.media, actions, cardArt, playerOpen && state.media != null) { playerOpen = false }
    }

    if (sheet) ComputersSheet(state, onDismiss = { sheet = false }, actions)
    if (linkDialog) SendLinkDialog(onDismiss = { linkDialog = false }) { url -> linkDialog = false; actions.onSendLink(url) }
}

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

// ---- header -------------------------------------------------------------------------------------------

/**
 * The 88 dp header: a 40 dp computer glyph, the computer's name (20 sp, tap to switch) and one status line: how it is
 * reached and the round trip, in tabular numerals, each unit ("9 ms", "Wi-Fi") kept whole. The search button is at the end.
 * Connecting shows a placeholder where the round trip will be; "update needed" says so under the line.
 */
@Composable
private fun HomeHeader(state: HomeState, onSwitch: () -> Unit, onSearch: () -> Unit) {
    val t = tokens
    val glyph = linkGlyphState(state.connection, state.path)
    val connecting = glyph == LinkGlyphState.CONNECTING
    val offline = glyph == LinkGlyphState.OFFLINE
    val units = buildList {
        addAll(connectionShort(state.connection, state.path).split(" · "))
        if (glyph == LinkGlyphState.DIRECT || glyph == LinkGlyphState.RELAY) state.rttMs?.let { add(stringResource(R.string.home_meta_rtt, it)) }
        if (glyph == LinkGlyphState.RELAY) add(stringResource(R.string.home_meta_encrypted))
    }
    val detail = when {
        state.updateNeeded && !offline -> stringResource(R.string.home_update_deskLink, state.name)
        connecting -> stringResource(if (state.relayAvailable) R.string.home_trying_paths else R.string.home_looking_on_wifi, state.name)
        else -> null
    }
    val dot = when {
        offline -> t.textFaint
        connecting -> t.accent
        state.updateNeeded -> t.amber
        else -> t.mint
    }
    // What the header shows is what TalkBack says: the switch sentence, then the status words, the round trip and the update note.
    val spoken = (listOf(stringResource(R.string.home_switch_computer, state.name, connectionShort(state.connection, state.path))) + units.drop(1) + listOfNotNull(detail)).joinToString(". ")
    val big = LocalDensity.current.fontScale > TextScale.LARGE
    val searchLabel = stringResource(R.string.home_search)
    Row(Modifier.fillMaxWidth().heightIn(min = 72.dp).padding(start = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .clip(DeskLinkShape.small)
                .semantics(mergeDescendants = true) { contentDescription = spoken }
                .clickable(role = Role.Button, onClick = onSwitch)
                .padding(horizontal = 4.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // At a large font the words need the width: the glyph steps aside, and the name stops growing at 1.3x so it never splits.
            if (!big) Icon(painterResource(R.drawable.sym_desktop_windows), contentDescription = null, tint = if (offline) t.textFaint else t.text, modifier = Modifier.size(32.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    // The computer's name is what this header says: two lines before anything is cut; no mono, it is a name.
                    org.desklink.mobile.ui.compose.components.CappedFontScale(1.3f) { Text(
                        state.name,
                        fontSize = if (big) 18.sp else 20.sp,
                        lineHeight = if (big) 24.sp else 26.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    ) }
                    Icon(painterResource(R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                }
                Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    // On the first line's middle (20 sp line, 8 dp dot) when the line wraps at a large font.
                    StatusDot(dot, Modifier.padding(top = with(LocalDensity.current) { 10.sp.toDp() } - 4.dp), size = 8.dp)
                    // A break only between units: "9 ms" and "Wi-Fi" never split, and a wrapped line ends in its "·", never starts with one.
                    Text(
                        units.mapIndexed { i, u -> u.replace(' ', '\u00A0') + if (i < units.lastIndex) "\u00A0·" else "" }.joinToString(" "),
                        style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp).merge(DeskLinkType.tabular),
                        color = t.textDim,
                    )
                }
                if (connecting) {
                    // A placeholder where the round trip will be, instead of a gap that jumps when it arrives.
                    Box(Modifier.padding(top = 4.dp).size(width = 96.dp, height = 10.dp).clip(RoundedCornerShape(5.dp)).shimmer())
                }
                detail?.let { Text(it, fontSize = 13.sp, lineHeight = 18.sp, color = t.textDim) }
            }
        }
        Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = searchLabel, onClick = onSearch), contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.sym_search), contentDescription = searchLabel, tint = t.text, modifier = Modifier.size(24.dp))
        }
    }
}

/**
 * The three things you came to do, equal tonal buttons in one row (one under another once the words would not fit). Dimmed, never
 * hidden, when the computer cannot take it: the hint says what is missing and a tap says how to get it.
 */
@Composable
private fun ActionTiles(state: HomeState, gate: (() -> Unit) -> Unit, actions: HomeActions) {
    val why = HomeDerive.whyNot(state)
    val off = why?.let { reasonText(it) }
    // Terminals works with the computer away: it opens the tab, which keeps its own sessions.
    val terminalsHint = if (state.live.terminals > 0) pluralStringResource(R.plurals.home_live_terminals, state.live.terminals, state.live.terminals) else null
    @Composable
    fun tile(action: String, icon: Int, title: String, run: () -> Unit, primary: Boolean, m: Modifier, compact: Boolean) {
        val blocked = HomeDerive.blocker(state, action)
        ActionTile(
            icon, title, { gate(run) }, m, primary = primary, enabled = blocked == null, compact = compact,
            hint = off ?: blocked?.let { stringResource(HomeDerive.needs(it), state.name) },
            onDisabledClick = { blocked?.let { actions.onBlocked(action, title, it) } },
        )
    }
    val labels = listOf(stringResource(R.string.home_desk_screen), stringResource(R.string.home_send_files), stringResource(R.string.tab_terminals))
    val tiles: List<@Composable (Modifier, Boolean) -> Unit> = listOf(
        { m, c -> tile(PaletteModel.Action.DESK_SCREEN, R.drawable.sym_desktop_windows, labels[0], actions.onDeskScreen, false, m, c) },
        { m, c -> tile(PaletteModel.Action.SEND_FILES, R.drawable.sym_upload_file, labels[1], actions.onSendFiles, false, m, c) },
        { m, c -> ActionTile(R.drawable.sym_terminal, labels[2], actions.onTerminals, m, hint = terminalsHint, compact = c) },
    )
    // From the width the tiles really get (a two-pane fold gives them less than the screen): three across while each
    // keeps its longest word whole (the label is capped at 1.3, as ActionTile draws it), else one under another,
    // in the compact icon-at-start form (UI-REDESIGN 2.8.7).
    androidx.compose.foundation.layout.BoxWithConstraints {
        // The names, and the one-word hints under them ("Connecting…").
        val word = longestWordDp(labels + listOfNotNull(off, terminalsHint), TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium), maxFontScale = 1.3f)
        if (tilesAcross(maxWidth.value, 3, gap = 8f, fixed = ACTION_TILE_PADDING, word = word) < 3) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { tiles.forEach { it(Modifier.fillMaxWidth(), true) } }
        } else {
            Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                tiles.forEach { it(Modifier.weight(1f).fillMaxHeight(), false) }
            }
        }
    }
}

/** An ActionTile's padding, both sides (dp): what of its width is not for words. */
private const val ACTION_TILE_PADDING = 24f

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

/** What each tile says under its name: why it is off, or what it will do. */
@Composable
private fun reasonText(why: NotReady): String = stringResource(
    when (why) {
        NotReady.UPDATE -> R.string.home_tile_update
        NotReady.CONNECTING -> R.string.connection_connecting
        NotReady.CANT_REACH -> R.string.connection_unavailable
        NotReady.OFFLINE -> R.string.connection_offline
    },
)

// ---- offline ------------------------------------------------------------------------------------------

/** The computer cannot be reached: what to expect, and the one button. The header above says which state it is in. */
@Composable
private fun OfflineBody(state: HomeState, actions: HomeActions) {
    val t = tokens
    val body = stringResource(if (state.connection == DeviceConnection.UNAVAILABLE) R.string.home_unavailable_unreachable else R.string.home_offline_body, state.name)
    Column(Inset.fillMaxWidth().then(if (rememberReducedMotion()) Modifier else Modifier.animateContentSize()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text(body, fontSize = 14.sp, lineHeight = 20.sp, color = t.textDim)
        PrimaryButton(stringResource(R.string.device_try_again), actions.onRetry, Modifier.fillMaxWidth(), icon = R.drawable.sym_refresh, height = 48.dp)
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
        SectionHeader(stringResource(R.string.home_things_to_check))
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
            Text(number.toString(), fontSize = 13.sp, fontWeight = FontWeight.Medium, style = DeskLinkType.tabular)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(check.title, style = DeskLinkType.rowTitle)
            Text(check.body, style = DeskLinkType.rowSummary, color = t.textDim)
            if (check.action != null && big) DeskTextButton(check.action, check.onAction, Modifier.padding(top = 4.dp))
        }
        if (check.action != null && !big) DeskTextButton(check.action, check.onAction)
    }
}

/** What does not need the computer stays tappable; what does says so. */
@Composable
private fun StillWorksOffline(state: HomeState, actions: HomeActions) {
    val cant = stringResource(R.string.home_offline_cant_reach)
    val works = stringResource(R.string.home_offline_works)
    val unreachable = stringResource(R.string.home_unavailable_offline, state.name)
    class Entry(val icon: Int, val label: String, val sub: String, val enabled: Boolean, val onClick: () -> Unit)
    val rows = listOf(
        Entry(R.drawable.sym_upload_file, stringResource(R.string.home_send_files), cant, false) { actions.onUnavailable(unreachable) },
        Entry(R.drawable.sym_desktop_windows, stringResource(R.string.home_desk_screen), cant, false) { actions.onUnavailable(unreachable) },
        Entry(R.drawable.sym_terminal, stringResource(R.string.tab_terminals), works, true) { actions.onTerminals() },
        Entry(R.drawable.sym_edit_note, stringResource(R.string.tab_notes), works, true) { actions.onNotes() },
        Entry(R.drawable.sym_folder, stringResource(R.string.bucket_title), works, true) { actions.onBucket() },
    )
    Column {
        SectionHeader(stringResource(R.string.home_still_works))
        // Off is shown by the words under the name and the dim glyph, never by fading the text below 4.5:1.
        rows.forEachIndexed { i, r ->
            ActionRow(r.icon, r.label, r.sub, spoken = if (r.enabled) "${r.label}. ${r.sub}" else "${r.label}. ${r.sub}. $unreachable", label = r.label, onClick = r.onClick, dimmed = !r.enabled, divider = i < rows.lastIndex)
        }
    }
}

// ---- quick actions ------------------------------------------------------------------------------------

/** Eight one-tap actions, four to a row (two at the largest font); "All actions" is the last one and "See all" opens it too. */
@Composable
private fun QuickActions(state: HomeState, gate: (() -> Unit) -> Unit, actions: HomeActions, onAll: () -> Unit, onSendLink: () -> Unit) {
    val t = tokens
    val o = state.offers
    // Every action is listed, whatever the computer has: one it cannot take is dimmed, and a tap says why and how to turn it on.
    val usable = HomeDerive.usable(state)
    val sharing = state.live.phoneScreen
    class Q(val id: String, val icon: Int, val label: String, val hue: androidx.compose.ui.graphics.Color?, val run: () -> Unit) { val blocked = HomeDerive.blocker(state, id) }
    val items = listOf(
        Q(PaletteModel.Action.SEND_CLIPBOARD, R.drawable.sym_content_paste, stringResource(R.string.home_tile_clipboard), t.hue.sky) { gate(actions.onSendClipboard) },
        Q(PaletteModel.Action.SEND_LINK, R.drawable.sym_link, stringResource(R.string.home_send_link), t.hue.sky) { gate(onSendLink) },
        // Notes and the Bucket live on this phone: never blocked by the link.
        Q(PaletteModel.Action.OPEN_NOTES, R.drawable.sym_edit_note, stringResource(R.string.tab_notes), t.hue.sand) { actions.onNotes() },
        Q(PaletteModel.Action.OPEN_BUCKET, R.drawable.sym_inventory, stringResource(R.string.bucket_title), t.hue.leaf) { actions.onBucket() },
        Q(PaletteModel.Action.SHARE_SCREEN, R.drawable.sym_mobile_screen_share, stringResource(if (sharing) R.string.home_stop_sharing else R.string.home_share_screen), t.hue.violet) { if (sharing) actions.onShareScreen() else gate(actions.onShareScreen) },
        Q(PaletteModel.Action.RING, R.drawable.sym_vibration, stringResource(R.string.home_ring_desk), t.hue.rose) { gate(actions.onRing) },
        Q(PaletteModel.Action.LOCK, R.drawable.sym_lock, stringResource(R.string.home_lock_desk), t.hue.teal) { gate(actions.onLock) },
        Q("action:all", R.drawable.sym_more_horiz, stringResource(R.string.home_all_actions), null) { onAll() },
    )
    // Only what the grid cannot show itself: clipboard sharing being off (the copied text is in "Recently").
    val clipboardLine = if (usable && o.clipboard && !state.clipboardOn) stringResource(R.string.home_tile_clipboard_off) else null
    Column {
        SectionHeader(stringResource(R.string.home_quick_actions)) { DeskTextButton(stringResource(R.string.home_see_all), onAll) }
        // Columns from the width the grid really gets: four while each tile keeps 76 dp (and the text is not crowded), else two.
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
            val columns = quickColumns(maxWidth.value, LocalDensity.current.fontScale)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items.chunked(columns).forEach { row ->
                    Row(Modifier.fillMaxWidth()) {
                        row.forEach { q ->
                            QuickActionTile(q.icon, q.label, q.run, Modifier.weight(1f), enabled = q.blocked == null, onDisabledClick = { q.blocked?.let { actions.onBlocked(q.id, q.label, it) } }, hue = q.hue)
                        }
                    }
                }
                clipboardLine?.let {
                    Text(it, fontSize = 12.sp, lineHeight = 16.sp, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp))
                }
            }
        }
    }
}

/** How many quick-action tiles go side by side in [widthDp]: four when each keeps 76 dp and the text is not crowded, else two. */
internal fun quickColumns(widthDp: Float, fontScale: Float): Int = if (fontScale <= TextScale.CROWDED && widthDp / 4 >= 76f) 4 else 2

/** "Notifications are off. Turn on": amber, one line, shown until Android has them. */
@Composable
private fun NotificationsNudge(onTurnOn: () -> Unit) {
    val t = tokens
    Row(
        Inset.fillMaxWidth().background(t.surface, DeskLinkShape.banner).padding(start = 16.dp, end = 6.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(painterResource(R.drawable.sym_notifications), contentDescription = null, tint = t.amber, modifier = Modifier.size(24.dp))
        // "Turn on" goes under the words when beside them "Notifications" would break.
        org.desklink.mobile.ui.compose.components.TextAndTrailing(
            Modifier.weight(1f),
            text = { Text(stringResource(R.string.home_notifications_off), fontSize = 14.sp, lineHeight = 19.sp, color = t.text, modifier = Modifier.padding(vertical = 8.dp)) },
            trailing = { org.desklink.mobile.ui.compose.DeskTextButton(stringResource(R.string.home_notifications_turn_on), onTurnOn) },
        )
    }
}

// ---- happening now ------------------------------------------------------------------------------------

/** What is running between the phone and the computer at this moment; absent when nothing is. */
@Composable
private fun HappeningNow(state: HomeState, actions: HomeActions, cardArt: androidx.compose.runtime.MutableState<androidx.compose.ui.geometry.Rect?>, onOpenPlayer: () -> Unit) {
    // animateContentSize: a session starting or a transfer ending moves what is below it smoothly.
    Column(Inset.fillMaxWidth().then(if (rememberReducedMotion()) Modifier else Modifier.animateContentSize()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (state.live.any) LiveStrip(state.live, actions.onEndLive)
        if (state.terminalAttention) {
            LiveBanner(
                stringResource(R.string.home_terminal_needs), stringResource(R.string.home_open), actions.onTerminals,
                icon = R.drawable.sym_terminal, detail = stringResource(R.string.home_terminal_needs_detail),
            )
        }
        state.transfer?.let { TransferRow(it, actions) }
        state.media?.let { MediaCard(it, actions, cardArt, onOpenPlayer) }
    }
}

/** The coral strip for live sessions: the first thing live is its title, the rest "Also live", and End always. */
@Composable
private fun LiveStrip(live: LiveSessions, onEnd: () -> Unit) {
    val parts = buildList {
        if (live.screen) add(R.drawable.sym_desktop_windows to stringResource(R.string.home_live_screen))
        if (live.terminals > 0) add(R.drawable.sym_terminal to pluralStringResource(R.plurals.home_live_terminals, live.terminals, live.terminals))
        if (live.phoneScreen) add(R.drawable.sym_mobile_screen_share to stringResource(R.string.home_live_phone_screen))
        live.audio?.let { add(R.drawable.sym_mic to stringResource(if (it == "mic") R.string.home_live_mic else R.string.home_live_sound)) }
        if (live.hearing) add(R.drawable.sym_volume_up to stringResource(R.string.home_live_hearing))
        if (live.glide) add(R.drawable.sym_mouse to stringResource(R.string.home_live_glide))
    }
    val (icon, first) = parts.first()
    val rest = parts.drop(1).joinToString(", ") { it.second }
    LiveBanner(
        first.replaceFirstChar { it.uppercase() }, stringResource(R.string.active_session_end), onEnd,
        icon = icon, detail = rest.takeIf { it.isNotEmpty() }?.let { stringResource(R.string.home_live_also, it) },
    )
}

// ---- recently -----------------------------------------------------------------------------------------

/**
 * "Recently": one flat list of what just happened between the two, from what Home already knows: the last files sent or
 * received, the newest terminal, and what is on this phone's clipboard while it is shared. Empty, it says what fills it.
 */
@Composable
private fun Recently(state: HomeState, actions: HomeActions) {
    val t = tokens
    val terminal = state.terminalNewest?.takeIf { state.terminalCount > 0 }
    val clipboard = state.clipboardPreview?.takeIf { state.clipboardOn }
    Column(Modifier.fillMaxWidth()) {
        SectionHeader(stringResource(R.string.home_recently)) {
            if (HomeDerive.moreFiles(state)) DeskTextButton(stringResource(R.string.home_see_all), actions.onOpenFiles)
            // Nothing yet: the one thing that fills it, while the computer can take it.
            else if (!HomeDerive.showRecentFiles(state) && HomeDerive.blocker(state, PaletteModel.Action.SEND_FILES) == null) {
                DeskTextButton(stringResource(R.string.home_send_files), actions.onSendFiles)
            }
        }
        // One clock for the whole list, once a minute: the rest of Home does not recompose for "2 min ago".
        val now by minuteClock()
        if (!HomeDerive.showRecentFiles(state) && terminal == null && clipboard == null) {
            Text(
                stringResource(R.string.home_recent_files_empty, state.name),
                fontSize = 14.sp, lineHeight = 20.sp, color = t.textDim,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            )
        }
        Column(Modifier.then(if (rememberReducedMotion()) Modifier else Modifier.animateContentSize())) {
            val tail = listOfNotNull(terminal, clipboard).size
            state.recent.forEachIndexed { i, record -> RecentFileRow(record, now, divider = i < state.recent.lastIndex || tail > 0) { actions.onOpenRecent(record) } }
            terminal?.let { name ->
                val line = state.terminalLines.lastOrNull { it.isNotBlank() }
                ActionRow(
                    R.drawable.sym_terminal, name, line ?: pluralStringResource(R.plurals.home_live_terminals, state.terminalCount, state.terminalCount),
                    spoken = listOfNotNull(name, line).joinToString(". "), label = stringResource(R.string.home_open), onClick = actions.onTerminals,
                    divider = clipboard != null, iconBox = 40.dp,
                )
            }
            clipboard?.let { text ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 64.dp).semantics(mergeDescendants = true) {}.padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Box(Modifier.width(40.dp), contentAlignment = Alignment.Center) {
                        Icon(painterResource(R.drawable.sym_content_paste), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
                    }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(stringResource(R.string.home_recent_clipboard), style = DeskLinkType.rowTitle)
                        Text(text, style = DeskLinkType.rowSummary, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@Composable
private fun TransferRow(transfer: HomeTransfer, actions: HomeActions) {
    val t = tokens
    val shape = DeskLinkShape.card
    val canCancel = HomeDerive.canCancel(transfer)
    // At a large system font the Cancel button goes under the file, and the percentage under its name.
    val big = LocalDensity.current.fontScale > TextScale.LARGE
    val cancel: @Composable () -> Unit = {
        TextButton(onClick = actions.onCancelTransfer, modifier = Modifier.heightIn(min = 48.dp)) {
            Text(stringResource(R.string.cancel), color = t.accentText, fontSize = 14.sp, fontWeight = FontWeight.Medium)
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
                val name: @Composable (Modifier) -> Unit = { Text(transfer.name, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = org.desklink.mobile.ui.compose.screen.transfers.nameLines(transfer.name), overflow = TextOverflow.MiddleEllipsis, modifier = it) }
                val label: @Composable () -> Unit = { Text(transfer.label, fontSize = 12.sp, color = t.textDim, style = DeskLinkType.tabular) }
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
        Column(Modifier.fillMaxWidth().clip(shape).background(t.surface)) {
            file(Modifier.fillMaxWidth())
            if (canCancel) Box(Modifier.fillMaxWidth().padding(end = 8.dp), contentAlignment = Alignment.CenterEnd) { cancel() }
        }
    } else {
        Row(Modifier.fillMaxWidth().clip(shape).background(t.surface), verticalAlignment = Alignment.CenterVertically) {
            file(Modifier.weight(1f))
            if (canCancel) cancel()
        }
    }
}

/** "4 min. ago" moves on once a minute, and only while Home is on screen (StartedEffect): nothing else on Home ticks. */
@Composable
private fun minuteClock(): androidx.compose.runtime.State<Long> {
    val now = remember { androidx.compose.runtime.mutableLongStateOf(System.currentTimeMillis()) }
    org.desklink.mobile.ui.compose.components.StartedEffect(Unit) {
        while (true) {
            now.longValue = System.currentTimeMillis()
            delay(60_000)
        }
    }
    return now
}

@Composable
private fun RecentFileRow(record: TransferRecord, now: Long, divider: Boolean, onOpen: () -> Unit) {
    val t = tokens
    val sizePx = with(LocalDensity.current) { 40.dp.roundToPx() }
    val preview by rememberFilePreview(record, sizePx)
    val kind = previewKind(record.mime, record.name)
    val whenText = android.text.format.DateUtils.getRelativeTimeSpanString(record.time, now, android.text.format.DateUtils.MINUTE_IN_MILLIS, android.text.format.DateUtils.FORMAT_ABBREV_RELATIVE).toString()
    val direction = stringResource(if (record.sent) R.string.home_transfer_sent else R.string.home_transfer_received)
    val meta = listOf(direction, whenText, org.desklink.mobile.helpers.Sizes.iec(record.size)).joinToString(" · ")
    val openLabel = stringResource(R.string.home_open_file)
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 64.dp)
                .clickable(role = Role.Button, onClickLabel = openLabel, onClick = onOpen)
                .semantics(mergeDescendants = true) {}
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // A picture when there is one; else the kind's glyph, monochrome like every other row.
            Box(Modifier.size(40.dp).clip(RoundedCornerShape(10.dp)), contentAlignment = Alignment.Center) {
                val bitmap = preview.bitmap
                if (bitmap != null) Image(bitmap.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                else Icon(painterResource(iconFor(kind)), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(record.name, style = DeskLinkType.rowTitle, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                Text(meta, style = DeskLinkType.rowSummary.merge(DeskLinkType.tabular), color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (divider) Box(Modifier.fillMaxWidth().padding(start = 72.dp, end = 16.dp).height(1.dp).background(t.hairline))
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
            fontSize = 14.sp, lineHeight = 20.sp, color = t.textDim,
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
    val t = tokens
    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp, top = 6.dp)) {
        Text(
            stringResource(R.string.home_your_computers),
            fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.Medium, color = t.text,
            modifier = Modifier.padding(start = 24.dp, end = 24.dp, bottom = 8.dp).semantics { heading() },
        )
        state.computers.forEach { computer ->
            val selected = computer.id == state.deviceId
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 64.dp)
                    .clickable(role = Role.Button) { onDismiss(); actions.onSelectComputer(computer.id) }
                    .semantics(mergeDescendants = true) { this.selected = selected }
                    .padding(horizontal = 24.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { LaptopGlyph(if (selected) t.accentText else t.textDim) }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(computer.name, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(connectionShort(computer.connection, computer.path), style = DeskLinkType.rowSummary, color = t.textDim)
                }
                if (selected) Icon(painterResource(R.drawable.ic_stroke_check), contentDescription = null, tint = t.accentText, modifier = Modifier.size(24.dp))
            }
        }
        FlatDivider(Modifier.padding(vertical = 4.dp), start = 24.dp)
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 56.dp)
                .clickable(role = Role.Button) { onDismiss(); actions.onPairAnother() }
                .padding(horizontal = 24.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Icon(painterResource(R.drawable.sym_add), contentDescription = null, tint = t.accentText, modifier = Modifier.size(24.dp))
            Text(stringResource(R.string.home_pair_another), style = DeskLinkType.rowTitle, color = t.accentText)
        }
    }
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
                textStyle = androidx.compose.ui.text.TextStyle(fontFamily = MonoFamily, fontSize = 14.sp),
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
