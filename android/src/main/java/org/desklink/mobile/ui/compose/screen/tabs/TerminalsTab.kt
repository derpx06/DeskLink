/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.tabs

import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.screenTopPadding
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import org.desklink.mobile.ui.compose.tabular
import androidx.compose.ui.text.style.TextOverflow
import org.desklink.mobile.ui.compose.components.Hairline
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.repeatOnLifecycle
import org.desklink.mobile.ui.compose.shell.LocalPageSettled
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.plugins.terminal.EndSessionDialog
import org.desklink.mobile.plugins.terminal.NewTerminalSheet
import org.desklink.mobile.plugins.terminal.TerminalRenameDialog
import org.desklink.mobile.ui.SessionGate
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.SessionPasswordDialog
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.LabelChip
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.ui.compose.components.SessionPreviews
import org.desklink.mobile.ui.compose.components.StartedEffect
import org.desklink.mobile.ui.compose.components.StatusDot
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.sessionPasswordLockedMessage
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.SessionPasswordDenial
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalSessionState

// ---- Terminals --------------------------------------------------------------------------------------------------

/** The phone-side check before terminals open (fingerprint or screen lock, if the person turned it on), per connection. */
enum class TerminalsGate { PENDING, OPEN, DENIED }

/** What the tab shows under its title. */
enum class TerminalsPanel {
    /** This kind of device cannot host terminals (a phone peer): greyed with the standard reason, never a skeleton then an error. */
    NOT_SUPPORTED,

    /** No terminal client for this computer (not paired, or gone). */
    UNAVAILABLE,

    /** The phone-only check was cancelled: "Locked", with Unlock. */
    GATE,

    /** The desk has terminal access off for this phone: Retry. */
    NOT_ALLOWED,

    /** The desk wants its session password: Enter password (or Retry while locked out). */
    LOCKED,

    /** Waiting for the check, or for a list that was asked for (bounded: [LOAD_FAILED] after [LIST_TIMEOUT_MS]). */
    LOADING,

    /** The computer is not connected and there is no list: said in words, with Try again (a discovery refresh). */
    DISCONNECTED,

    /** Connected, but the list did not come in time: "Couldn't load terminals", with Try again. */
    LOAD_FAILED,

    /** The sessions, the launchers, search. */
    LIST,
}

/**
 * Whether the Terminals title's control (the search button, 48 dp and its margins) goes on its own row. "Terminals" at 30 sp
 * needs ~150 dp per unit of font scale, so at a large font it would break mid-word (F39).
 */
internal fun terminalsControlsOwnRow(screenWidthDp: Int, fontScale: Float): Boolean = screenWidthDp - 76 < 150 * fontScale

/**
 * Terminal access was off at the computer and the tab shows it; the computer's settings report (sent on every change) now says
 * it is on: the list is asked for again, with no tap on Try again.
 */
fun listAgainWhenDeskReportsAccess(deskSaysOn: Boolean, refused: Boolean) = deskSaysOn && refused

/** How long a list request is awaited, link up, before the tab says it could not load. */
const val LIST_TIMEOUT_MS = 8_000L

fun terminalsPanel(hasClient: Boolean, gate: TerminalsGate, state: TerminalClientState, loadTimedOut: Boolean = false, supported: Boolean = true): TerminalsPanel = when {
    !supported -> TerminalsPanel.NOT_SUPPORTED
    !hasClient -> TerminalsPanel.UNAVAILABLE
    gate == TerminalsGate.DENIED -> TerminalsPanel.GATE
    gate == TerminalsGate.PENDING -> TerminalsPanel.LOADING
    // No list and no link (never connected, or lost with the list): what the desk said before is stale, and a list cannot come.
    !state.listLoaded && state.link != TerminalLinkState.CONNECTED -> TerminalsPanel.DISCONNECTED
    state.notAllowed -> TerminalsPanel.NOT_ALLOWED
    state.passwordNeeded != null -> TerminalsPanel.LOCKED
    !state.listLoaded -> if (loadTimedOut) TerminalsPanel.LOAD_FAILED else TerminalsPanel.LOADING
    else -> TerminalsPanel.LIST
}

/** What a card says beyond the screen's lines. */
sealed interface SessionStatus {
    data object Ended : SessionStatus
    data class Exited(val code: Long) : SessionStatus
    data object Here : SessionStatus
    data object Elsewhere : SessionStatus
}

fun sessionStatus(s: TerminalSessionState): SessionStatus? = when {
    s.gone -> SessionStatus.Ended
    s.exitStatus != null -> SessionStatus.Exited(s.exitStatus)
    s.attached -> SessionStatus.Here
    s.attachedElsewhere -> SessionStatus.Elsewhere
    else -> null
}

/** The words of a row's pill, the same as the computer's list: who has the session open, or what it waits for (every session runs on the computer). */
enum class SessionPill { ENDED, EXITED, WAITING, THIS_PHONE, ANOTHER_PHONE, COMPUTER_ONLY }

/** [waiting]: the last lines on this phone's screen of the session ask something (a prompt); only a session this phone receives can say so. */
fun sessionPill(s: TerminalSessionState, waiting: Boolean): SessionPill = when (sessionStatus(s)) {
    SessionStatus.Ended -> SessionPill.ENDED
    is SessionStatus.Exited -> SessionPill.EXITED
    else -> when {
        waiting -> SessionPill.WAITING
        s.attached -> SessionPill.THIS_PHONE
        s.attachedElsewhere -> SessionPill.ANOTHER_PHONE
        else -> SessionPill.COMPUTER_ONLY
    }
}

/** Sessions whose name matches [query] (the name as shown), all of them for a blank query. */
fun <T> matchingSessions(sessions: List<T>, query: String, name: (T) -> String): List<T> =
    if (query.isBlank()) sessions else sessions.filter { name(it).contains(query.trim(), ignoreCase = true) }

/** What the tab asks of its owner; everything else (search, the sheets and dialogs) it keeps itself. */
class TerminalsActions(
    val onOpen: (String) -> Unit = {},
    /** A launcher ("claude", "codex") or null for a shell, in a folder or null; the terminal opens once it exists. */
    val onNew: (launcher: String?, cwd: String?) -> Unit = { _, _ -> },
    val onRetry: () -> Unit = {},
    val onEnterPassword: () -> Unit = {},
    val onUnlock: () -> Unit = {},
    val onRename: (id: String, name: String) -> Unit = { _, _ -> },
    val onEnd: (id: String) -> Unit = {},
    val onRestart: (TerminalSessionState) -> Unit = {},
    /** A dimmed "new terminal" was tapped with the computer not connected: say so and look for it again (never starts anything). */
    val onUnavailable: () -> Unit = {},
    /** Terminal access is off at the computer and it can be asked (asks.json terminalAccess), and where that ask stands. */
    val askable: Boolean = false,
    val askState: org.desklink.mobile.plugins.desksettings.AskBook.State? = null,
    val onAskComputer: () -> Unit = {},
)

/**
 * The one list of terminal sessions on the computer: launcher tiles (a shell, Claude Code, Codex), a dark card per session
 * (open, rename, end, restart), search, and an honest state when they are locked, not allowed or the link is down. The terminal
 * screen shows one session and lists nothing. Sessions are not attached here: only a tap opens one.
 */
@Composable
fun TerminalsTab(
    deviceId: String,
    deskName: String,
    onOpenSession: (String) -> Unit,
    onNewTerminal: (launcher: String?, cwd: String?) -> Unit,
    onMessage: (String) -> Unit = {},
    /** Compat: false for a peer that cannot host terminals. */
    supported: Boolean = true,
) {
    val context = LocalContext.current
    val activity = remember(context) { context.findFragmentActivity() }
    val client = remember(deviceId) { DeskLinkApplication.getInstance().terminalClient(deviceId) }
    val state by (client?.state ?: remember { kotlinx.coroutines.flow.MutableStateFlow(TerminalClientState()) }).collectAsState()
    // Leaving the tab stops the output of what its pane showed (not a rotation; one on the full screen is held there and stays).
    androidx.compose.runtime.DisposableEffect(client) { onDispose { if (activity?.isChangingConfigurations != true) client?.detachAll() } }

    // The phone-only check, once per connection (it answers at once when already passed or not asked for).
    var gate by remember(deviceId) { mutableStateOf(if (activity == null) TerminalsGate.OPEN else TerminalsGate.PENDING) }
    var gateRuns by remember { mutableIntStateOf(0) }
    // Not while the page is only peeking in during a swipe: the prompt comes when the tab is the one selected.
    val settled = LocalPageSettled.current
    LaunchedEffect(deviceId, gateRuns, settled) {
        if (supported && settled && activity != null && client != null) {
            gate = TerminalsGate.PENDING
            SessionGate.check(activity, deviceId, onOpen = { gate = TerminalsGate.OPEN }, onDenied = { gate = TerminalsGate.DENIED })
        }
    }

    val connected = state.link == TerminalLinkState.CONNECTED
    // A list request in flight is awaited for a while only: then "Couldn't load terminals", never a skeleton for ever. Restarted by
    // the link coming back, by Try again and by the phone's own check; the list arriving (or the link going) ends it.
    var listTries by remember { mutableIntStateOf(0) }
    var loadTimedOut by remember(deviceId) { mutableStateOf(false) }
    val awaitingList = client != null && gate == TerminalsGate.OPEN && connected && !state.listLoaded && !state.notAllowed && state.passwordNeeded == null
    LaunchedEffect(awaitingList, listTries, gateRuns) {
        loadTimedOut = false
        if (awaitingList) {
            kotlinx.coroutines.delay(LIST_TIMEOUT_MS)
            loadTimedOut = true
        }
    }
    val panel = terminalsPanel(client != null, gate, state, loadTimedOut, supported)
    // Terminal access turned on at the computer while this tab shows it off: the desk's settings report says so; load the list.
    val deskPlugin = DeskLinkApplication.getInstance().getDevice(deviceId)?.getPlugin(org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin::class.java)
    val deskSaysOn = deskPlugin?.let { @Suppress("UNUSED_VARIABLE") val c = it.asksChanged; it.reportedOn("terminalAccess") } == true
    LaunchedEffect(deskSaysOn, state.notAllowed) {
        if (listAgainWhenDeskReportsAccess(deskSaysOn, state.notAllowed)) { listTries++; client?.refresh() }
    }
    // Sessions can also start at the desk, which is not announced: look again while this tab is on screen.
    StartedEffect(client, connected, panel) {
        while (client != null && connected && (panel == TerminalsPanel.LIST || panel == TerminalsPanel.LOADING) && gate == TerminalsGate.OPEN) {
            client.refresh()
            kotlinx.coroutines.delay(REFRESH_MS)
        }
    }
    var tick by remember { mutableIntStateOf(0) }
    var labelsRevision by remember { mutableIntStateOf(0) }
    StartedEffect(panel) {
        while (panel == TerminalsPanel.LIST) {
            kotlinx.coroutines.delay(PREVIEW_MS)
            tick++
        }
    }
    // Back from the terminal screen: names given there, and new tiles may be tapped again.
    var launching by remember { mutableStateOf(false) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { labelsRevision++; launching = false }
    // A session this phone asked for from here is the terminal screen's to open; one that arrives with nobody asking (the person
    // went back first) is nobody's. Only while this tab is the foreground screen, so the screen that asked still sees its own.
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(client, state.createdId, lifecycle) {
        if (client != null && state.createdId != null) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { client.consumeCreated() }
    }
    val start: (String?, String?) -> Unit = { launcher, cwd -> if (!launching) { launching = true; onNewTerminal(launcher, cwd) } }
    val labels = remember(labelsRevision, deviceId) { SessionPreviews.labels(context, deviceId) }
    val previews = remember(state, tick, labelsRevision, panel) {
        if (panel == TerminalsPanel.LIST) SessionPreviews.of(context, deviceId, lineCount = 2).associateBy { it.id } else emptyMap()
    }

    // The desk's session password: asked here, as in the terminal screen. Cancelled, the tab says "Locked" until asked again.
    var passwordDismissed by remember(state.passwordNeeded == null) { mutableStateOf(false) }
    val needed = state.passwordNeeded
    LaunchedEffect(needed) { if (needed == SessionPasswordDenial.Wrong) SessionGate.forget(context, deviceId) }
    var typed by remember(deviceId) { mutableStateOf<String?>(null) }
    // The client keeps a password only once the computer took it.
    val taken = remember(state, typed) { typed != null && org.desklink.mobile.DeskLinkApplication.getInstance().sessionPassword(deviceId) == typed }
    SessionGate.OfferOnceAccepted(activity, deviceId, typed, taken) { typed = null }
    if (client != null && gate == TerminalsGate.OPEN && needed != null && needed !is SessionPasswordDenial.Locked && !passwordDismissed) {
        SessionPasswordDialog(
            wrong = needed == SessionPasswordDenial.Wrong,
            onSubmit = { password ->
                typed = password
                client.unlock(password)
            },
            onDismiss = {
                passwordDismissed = true
                client.cancelUnlock()
            },
        )
    }

    val asker = DeskLinkApplication.getInstance().getDevice(deviceId)?.getPlugin(org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin::class.java)
    val ended = stringResource(R.string.terminal_snack_ended)
    val needsLink = stringResource(R.string.terminal_needs_link, deskName)
    TerminalsContent(
        deskName = deskName,
        panel = panel,
        state = state,
        previews = previews,
        labels = labels,
        busy = launching,
        liveClient = client,
        detailLines = { id -> SessionPreviews.of(context, deviceId, lineCount = 60).firstOrNull { it.id == id }?.lines.orEmpty() },
        actions = TerminalsActions(
            onOpen = onOpenSession,
            onNew = start,
            // Not connected: the same action as the Home screen's Try again (look for the computer again); else ask for the list again.
            onRetry = {
                if (!connected) org.desklink.mobile.BackgroundService.ForceRefreshConnections(context)
                listTries++
                client?.refresh()
            },
            askable = asker?.let { @Suppress("UNUSED_VARIABLE") val c = it.asksChanged; it.askable("terminalAccess") } == true,
            askState = asker?.askState("terminalAccess"),
            onAskComputer = { asker?.askDesk("terminalAccess") },
            onEnterPassword = { passwordDismissed = false },
            onUnlock = { gateRuns++ },
            onRename = { id, name -> SessionPreviews.setLabel(context, deviceId, id, name); labelsRevision++ },
            onEnd = { id -> client?.close(id); onMessage(ended) },
            onUnavailable = { client?.refresh(); onMessage(needsLink) },
            onRestart = { session ->
                // One restart at a time: a second tap while the first is starting must not close a session with nothing to replace it.
                if (!launching) {
                    client?.close(session.id)
                    // A shell in the folder it was in, not the computer's default (agent CLIs are not started from the phone).
                    start(null, session.cwd)
                }
            },
        ),
    )
}

private fun Context.findFragmentActivity(): FragmentActivity? {
    var c: Context? = this
    while (c is ContextWrapper) {
        if (c is FragmentActivity) return c
        c = c.baseContext
    }
    return null
}

/** The tab with everything it shows passed in, so it can be drawn in every state. */
@Composable
fun TerminalsContent(
    deskName: String,
    panel: TerminalsPanel,
    state: TerminalClientState,
    previews: Map<String, SessionPreview>,
    /** The names people gave sessions, by id. */
    labels: Map<String, String>,
    actions: TerminalsActions,
    /** A terminal is being started: the rows wait for it, so a second tap is not a second session. */
    busy: Boolean = false,
    /** The tail of a session's screen for the detail pane of a wide window (what this phone already holds of it). */
    detailLines: (String) -> List<String> = { emptyList() },
    /** On a wide window the detail pane draws the real terminal through this client; null keeps the text snapshot (previews, tests). */
    liveClient: org.desklink.mobile.webrtc.terminal.TerminalClient? = null,
) {
    val t = tokens
    val context = LocalContext.current
    val connected = state.link == TerminalLinkState.CONNECTED
    val live = state.sessions.filter { !it.gone }
    var searching by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    var newSheet by rememberSaveable { mutableStateOf(false) }
    var renaming by rememberSaveable { mutableStateOf<String?>(null) }
    var ending by rememberSaveable { mutableStateOf<String?>(null) }
    val listed = panel == TerminalsPanel.LIST
    val wide = org.desklink.mobile.ui.compose.components.rememberWidthClass() != org.desklink.mobile.ui.compose.components.WidthClass.Compact
    // Wide window: a tap picks the session for the detail pane; the pane's button opens the terminal screen.
    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    val twoPane = wide && listed
    val listPane: @Composable () -> Unit = {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    // One column on a wide screen (a tablet): lines stay short. The page's side padding: 12 on a phone, 4 / 28 in a list pane.
    val side = if (wide) PaddingValues(start = 4.dp, end = 28.dp) else PaddingValues(horizontal = 12.dp)
    val gap = org.desklink.mobile.ui.compose.components.pageGap(wide)
    org.desklink.mobile.ui.compose.components.FrostedTop(header = {
    // On a tablet the title is where every other tab has it.
    Box(Modifier.fillMaxWidth(), contentAlignment = if (wide) Alignment.TopStart else Alignment.TopCenter) {
    Column(Modifier.widthIn(max = 720.dp).padding(side)) {
        // When the title and its control do not fit one line (the title broke mid-word): the control gets its own row.
        val big = terminalsControlsOwnRow(androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp, androidx.compose.ui.platform.LocalDensity.current.fontScale)
        val controls: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = {
            if (listed && state.sessions.isNotEmpty()) {
                org.desklink.mobile.ui.compose.components.CircleIconButton(
                    R.drawable.sym_search, stringResource(R.string.terminal_search), { searching = !searching; if (!searching) query = "" },
                    Modifier.semantics { selected = searching },
                )
            }
            // The round "+": a tap starts a shell at once; a long press opens the sheet that chooses where.
            if (listed) AccentPlus(
                stringResource(R.string.terminal_new_terminal),
                { if (!connected) actions.onUnavailable() else if (!busy) actions.onNew(null, null) },
                modifier = Modifier.alpha(if (connected && !busy) 1f else 0.5f),
                onLongClick = { if (!connected) actions.onUnavailable() else if (!busy) newSheet = true },
                onLongClickLabel = stringResource(R.string.terminal_new_choose),
            )
        }
        // The last session ended with the search open: nothing to search, and its button is gone.
        LaunchedEffect(state.sessions.isEmpty()) { if (state.sessions.isEmpty()) { searching = false; query = "" } }
        // The title is 36 sp: when the pane is too narrow for it and the two round buttons, the buttons take their own row.
        androidx.compose.foundation.layout.BoxWithConstraints {
        val own = big || maxWidth < 190.dp * androidx.compose.ui.platform.LocalDensity.current.fontScale.coerceAtLeast(1f) + 112.dp
        Column {
        Row(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            SerifTitle(stringResource(R.string.terminal_section), Modifier.weight(1f), mark = true)
            if (!own) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) { controls() }
        }
        Text(
            when {
                panel == TerminalsPanel.NOT_SUPPORTED -> stringResource(R.string.settings_not_available_on, deskName)
                panel == TerminalsPanel.UNAVAILABLE || panel == TerminalsPanel.DISCONNECTED || !connected -> stringResource(R.string.terminal_status_reconnecting)
                // Not "No terminals" while the list is unknown.
                panel == TerminalsPanel.LOAD_FAILED -> stringResource(R.string.terminals_load_failed_title)
                // Locked, turned off or still loading: how many there are is not known (or not to be told).
                !listed -> stringResource(R.string.terminal_origin_desk, deskName)
                live.isEmpty() -> stringResource(R.string.terminals_subtitle_none, deskName)
                else -> pluralStringResource(R.plurals.terminal_count_on, live.size, live.size, deskName)
            },
            style = DeskLinkType.tabSub, color = t.textDim, modifier = Modifier.padding(top = 6.dp),
        )
        if (own && listed) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) { controls() }
        }
        }
        if (listed && searching) {
            PillSearchField(
                query, { query = it.take(80) }, stringResource(R.string.terminal_search_hint), stringResource(R.string.palette_clear),
                Modifier.padding(top = 14.dp),
            )
        }
    }
    }
    }) { headHeight ->
        val top = headHeight + gap - 6.dp
        Box(Modifier.fillMaxSize().widthIn(max = 720.dp).padding(side)) {
        val noticeTop = Modifier.padding(top = top)
        when (panel) {
            TerminalsPanel.NOT_SUPPORTED -> Notice(noticeTop, R.drawable.sym_terminal, stringResource(R.string.terminal_section), stringResource(R.string.settings_not_available_on, deskName))
            TerminalsPanel.UNAVAILABLE -> Notice(noticeTop, R.drawable.sym_terminal, stringResource(R.string.terminal_section), stringResource(R.string.terminals_unavailable, deskName))
            TerminalsPanel.DISCONNECTED -> Notice(
                noticeTop, R.drawable.sym_terminal, stringResource(R.string.terminals_disconnected_title, deskName), stringResource(R.string.terminals_disconnected_message),
                action = stringResource(R.string.terminal_retry), onAction = actions.onRetry,
            )
            TerminalsPanel.LOAD_FAILED -> Notice(
                noticeTop, R.drawable.sym_terminal, stringResource(R.string.terminals_load_failed_title), stringResource(R.string.terminals_load_failed_message, deskName),
                action = stringResource(R.string.terminal_retry), onAction = actions.onRetry,
            )
            TerminalsPanel.GATE -> Notice(
                noticeTop, R.drawable.sym_lock, stringResource(R.string.terminal_locked_title), stringResource(R.string.terminals_gate_message),
                action = stringResource(R.string.terminals_unlock), onAction = actions.onUnlock,
            )
            TerminalsPanel.NOT_ALLOWED -> {
                // The one action: ask the computer (or, from an older one that cannot be asked, try again).
                val ask = actions.askState
                val waiting = ask == org.desklink.mobile.plugins.desksettings.AskBook.State.WAITING || ask == org.desklink.mobile.plugins.desksettings.AskBook.State.BLOCKED
                Notice(
                    noticeTop, R.drawable.sym_lock, stringResource(R.string.terminal_not_allowed_title),
                    when {
                        !actions.askable -> stringResource(R.string.terminal_not_allowed_message)
                        ask != null -> org.desklink.mobile.ui.compose.components.askWords(ask, deskName)
                        else -> stringResource(R.string.terminal_ask_message, deskName)
                    },
                    action = when {
                        !actions.askable -> stringResource(R.string.terminal_retry)
                        waiting -> null
                        ask == null -> stringResource(R.string.ask_on_computer)
                        else -> stringResource(R.string.ask_again)
                    },
                    onAction = if (actions.askable) actions.onAskComputer else actions.onRetry,
                )
            }
            TerminalsPanel.LOCKED -> {
                val denial = state.passwordNeeded
                val lockedOut = denial is SessionPasswordDenial.Locked
                Notice(
                    noticeTop, R.drawable.sym_lock, stringResource(R.string.terminal_locked_title),
                    if (denial is SessionPasswordDenial.Locked) sessionPasswordLockedMessage(context, denial.seconds) else stringResource(R.string.session_password_message),
                    action = stringResource(if (lockedOut) R.string.terminal_retry else R.string.terminal_enter_password),
                    onAction = if (lockedOut) actions.onRetry else actions.onEnterPassword,
                )
            }
            TerminalsPanel.LOADING -> Loading(noticeTop)
            TerminalsPanel.LIST -> {
                // Derived once per change, not on every recomposition (the preview tick, a search keystroke).
                val names = remember(state.sessions, labels, previews) {
                    state.sessions.associate { s ->
                        s.id to (labels[s.id] ?: previews[s.id]?.name ?: SessionPreviews.agentName(context, s.title) ?: s.cwd?.takeIf { it.isNotBlank() } ?: s.title.ifBlank { s.id.take(8) })
                    }
                }
                val shown = remember(state.sessions, query, names) { matchingSessions(state.sessions, query) { names[it.id].orEmpty() } }
                // One column of flat rows, also on a tablet (the 720 dp column above): a grid left the last session alone on its row.
                val full: (LazyGridItemSpanScope.() -> GridItemSpan) = { GridItemSpan(maxLineSpan) }
                val gridState = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
                org.desklink.mobile.ui.compose.TrackAtmosphere(gridState)
                LazyVerticalGrid(
                    columns = GridCells.Fixed(1),
                    modifier = Modifier.fillMaxSize(),
                    state = gridState,
                    contentPadding = PaddingValues(top = top, bottom = 100.dp + org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    if (state.sessions.isEmpty()) {
                        item(key = "none", span = full) {
                            // One glyph, one sentence, one action: the list says what to do, not a void with two lines at its top.
                            EmptyState(R.drawable.sym_terminal, stringResource(R.string.terminals_none_title), stringResource(R.string.terminals_none_body)) {
                                org.desklink.mobile.ui.compose.PrimaryButton(
                                    stringResource(R.string.terminal_empty_hint), { if (!connected) actions.onUnavailable() else if (!busy) actions.onNew(null, null) },
                                    enabled = connected && !busy,
                                )
                            }
                        }
                    } else {
                        if (shown.isEmpty()) {
                            item(key = "nomatch", span = full) {
                                Text(stringResource(R.string.terminals_no_match, query.trim()), style = DeskLinkType.tabSub, color = t.textDim)
                            }
                        }
                        // A lone session takes the whole width rather than the left cell of two.
                        items(shown, key = { it.id }, span = { if (shown.size == 1) GridItemSpan(maxLineSpan) else GridItemSpan(1) }) { session ->
                            val preview = previews[session.id]
                            val name = names[session.id].orEmpty()
                            val finished = session.gone || session.exitStatus != null
                            Box(if (org.desklink.mobile.ui.compose.LocalReducedMotion.current) Modifier else Modifier.animateItem()) {
                                SessionRow(
                                    name = name,
                                    // The folder; the computer's name when the folder is already the row's name (a session with no name of its own).
                                    origin = session.cwd?.takeIf { it.isNotBlank() && it != name } ?: stringResource(R.string.terminal_origin_desk, deskName),
                                    size = stringResource(R.string.terminal_session_size, session.cols, session.rows),
                                    // The last line of what the session printed; nothing printed here yet: an invitation, not an empty row.
                                    preview = preview?.lines?.filter { it.isNotBlank() }?.takeLast(2).orEmpty(),
                                    pill = sessionPill(session, preview?.waiting == true),
                                    exitCode = (sessionStatus(session) as? SessionStatus.Exited)?.code,
                                    menu = { SessionMenu(name, connected, onRename = { renaming = session.id }, onEnd = { ending = session.id }) },
                                    onOpen = { if (twoPane) selectedId = session.id else actions.onOpen(session.id) },
                                    selected = twoPane && session.id == (selectedId?.takeIf { id -> live.any { it.id == id } } ?: live.firstOrNull()?.id),
                                    action = if (finished && connected) ({ DeskTextButton(stringResource(R.string.terminal_restart), { actions.onRestart(session) }, enabled = !busy) }) else null,
                                )
                            }
                        }
                        item(key = "footnote", span = full) {
                            Text(stringResource(R.string.terminals_keep_running, deskName), style = DeskLinkType.cardMeta, color = t.textDim, modifier = Modifier.padding(top = 6.dp))
                        }
                    }
                }
            }
        }
        }
    }
    }
    }
    if (twoPane) {
        org.desklink.mobile.ui.compose.components.TwoPane(
            list = listPane,
            detail = {
                val pick = state.sessions.firstOrNull { it.id == selectedId && !it.gone } ?: live.firstOrNull()
                SessionDetailPane(
                    session = pick,
                    name = pick?.let { p -> labels[p.id] ?: previews[p.id]?.name ?: SessionPreviews.agentName(context, p.title) ?: p.cwd?.takeIf { it.isNotBlank() } ?: p.title.ifBlank { p.id.take(8) } },
                    lines = pick?.let { detailLines(it.id) }.orEmpty(),
                    liveClient = liveClient.takeIf { state.link == org.desklink.mobile.webrtc.terminal.TerminalLinkState.CONNECTED },
                    deskName = deskName,
                    pill = pick?.let { sessionPill(it, previews[it.id]?.waiting == true) },
                    onOpen = { pick?.let { actions.onOpen(it.id) } },
                )
            },
            listWidth = 400.dp, divider = false,
        )
    } else listPane()

    if (newSheet) {
        NewTerminalSheet(deskName, state.folders, onDismiss = { newSheet = false }) { launcher, cwd ->
            newSheet = false
            actions.onNew(launcher, cwd)
        }
    }
    state.sessions.firstOrNull { it.id == renaming }?.let { session ->
        TerminalRenameDialog(
            initial = labels[session.id].orEmpty(),
            onDismiss = { renaming = null },
            onConfirm = { actions.onRename(session.id, it); renaming = null },
        )
    }
    state.sessions.firstOrNull { it.id == ending }?.let { session ->
        EndSessionDialog(onDismiss = { ending = null }) { actions.onEnd(session.id); ending = null }
    }
}

/** The three dots on a row: rename, and end (which the computer must be reachable for). */
@Composable
private fun SessionMenu(name: String, connected: Boolean, onRename: () -> Unit, onEnd: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_more_vert), contentDescription = stringResource(R.string.terminal_session_options, name), tint = tokens.textDim)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.terminal_rename)) }, onClick = { open = false; onRename() })
            DropdownMenuItem(text = { Text(stringResource(R.string.terminal_close_session)) }, enabled = connected, onClick = { open = false; onEnd() })
        }
    }
}

/**
 * A session as the design's card: its name and size above, a dark block with what it last printed and a cursor, and (only when
 * it is worth saying) a pill: waiting for input, ended, open on another phone. A tap anywhere on the card opens it; the menu is its own target.
 */
@Composable
private fun SessionRow(
    name: String,
    origin: String,
    size: String,
    preview: List<String>,
    pill: SessionPill,
    exitCode: Long?,
    menu: @Composable () -> Unit,
    onOpen: () -> Unit,
    selected: Boolean = false,
    /** Beside the state, inside the card: "Restart" of a finished session. */
    action: (@Composable () -> Unit)? = null,
) {
    SessionCard(
        name = org.desklink.mobile.ui.compose.isolatedRun(name),
        meta = org.desklink.mobile.ui.compose.ltrRun(size),
        live = pill != SessionPill.ENDED && pill != SessionPill.EXITED,
        lines = preview, selected = selected, onClick = onOpen, trailing = menu,
        emptyHint = stringResource(R.string.terminal_preview_open),
        footer = {
            val place = @Composable { m: Modifier -> Text(org.desklink.mobile.ui.compose.isolatedRun(origin), style = DeskLinkType.metaSmall, color = tokens.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = m.padding(start = 4.dp)) }
            // Large text, or a button beside the state: one under the other.
            if (action == null && androidx.compose.ui.platform.LocalDensity.current.fontScale <= 1.3f) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) { place(Modifier.weight(1f)); PillLabel(pill, exitCode) }
                return@SessionCard
            }
            place(Modifier.padding(top = 2.dp, bottom = 6.dp))
            if (action == null) PillLabel(pill, exitCode)
            else Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) { PillLabel(pill, exitCode); action() }
        },
    )
}

/** "Running here", "Running on phone" (neutral) or "Waiting for input" (warm): what a row's state is, in words. */
@Composable
private fun PillLabel(pill: SessionPill, exitCode: Long?) {
    val t = tokens
    val text = when (pill) {
        SessionPill.ENDED -> stringResource(R.string.terminal_chip_ended)
        SessionPill.EXITED -> stringResource(R.string.terminal_chip_exited, exitCode ?: 0)
        SessionPill.WAITING -> stringResource(R.string.terminal_pill_waiting)
        SessionPill.THIS_PHONE -> stringResource(R.string.terminal_pill_this_phone)
        SessionPill.ANOTHER_PHONE -> stringResource(R.string.terminal_open_elsewhere)
        SessionPill.COMPUTER_ONLY -> stringResource(R.string.terminal_pill_computer)
    }
    val warm = pill == SessionPill.WAITING
    Box(
        // At most 170 dp (more as the font grows): "Open on another phone" goes to two lines instead of past the edge.
        Modifier.widthIn(max = 170.dp * androidx.compose.ui.platform.LocalDensity.current.fontScale.coerceAtLeast(1f)).heightIn(min = 28.dp).clip(RoundedCornerShape(14.dp)).background(if (warm) t.coralContainer else t.surface2).padding(horizontal = 12.dp, vertical = 4.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = DeskLinkType.metaSmall.copy(fontWeight = FontWeight.Medium), color = if (warm) t.coralText else t.textDim, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
    }
}

/** An explanation with at most one way forward. */
@Composable
private fun Notice(modifier: Modifier, icon: Int, title: String, message: String, action: String? = null, onAction: () -> Unit = {}) {
    // Scrolls: at the largest text the explanation and its button are taller than the screen, and a button squeezed under 48 dp is no target.
    // A state that appears (disconnected, could not load) is read out when it does.
    Box(modifier.padding(bottom = org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current).fillMaxSize().verticalScroll(rememberScrollState()).semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite }, contentAlignment = Alignment.Center) {
        EmptyState(icon, title, message) { if (action != null) org.desklink.mobile.ui.compose.PrimaryButton(action, onAction, height = 48.dp) }
    }
}

/** Loading the list: cards shaped like the real ones (a name line over a dark block), with a sheen. */
@Composable
private fun Loading(modifier: Modifier) {
    val label = stringResource(R.string.terminal_loading)
    Column(modifier.fillMaxSize().padding(vertical = 8.dp).semantics { contentDescription = label }, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        repeat(2) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.fillMaxWidth(0.35f).height(16.dp).clip(RoundedCornerShape(4.dp)).shimmer())
                Box(Modifier.fillMaxWidth().height(96.dp).clip(RoundedCornerShape(24.dp)).shimmer())
            }
        }
    }
}

private const val REFRESH_MS = 5_000L
private const val PREVIEW_MS = 2_000L


/**
 * The picked session on a wide window, as the design's pane: its name and "On manas-82xf - 110x41" above, "Full screen" at the end,
 * the live terminal in a dark block with the Esc / Tab / Ctrl+C / arrow keys under it (what this phone last held when there is no live link).
 */
@Composable
private fun SessionDetailPane(session: TerminalSessionState?, name: String?, lines: List<String>, liveClient: org.desklink.mobile.webrtc.terminal.TerminalClient?, deskName: String, pill: SessionPill?, onOpen: () -> Unit) {
    val t = tokens
    Box(Modifier.fillMaxSize().screenTopPadding().padding(end = 22.dp, bottom = 18.dp)) {
        // A live terminal is attached to one session at a time: a new pick fades in (no second pane stays alive to cross-fade).
        androidx.compose.runtime.key(session?.id) {
            org.desklink.mobile.ui.compose.components.DetailPane(Modifier.fillMaxSize().enter()) {
                if (session == null || name == null || pill == null) {
                    Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        org.desklink.mobile.ui.compose.components.QuietHint(stringResource(R.string.terminals_none_detail_title), stringResource(R.string.terminals_none_detail_body, deskName))
                    }
                    return@DetailPane
                }
                Row(Modifier.fillMaxWidth().padding(bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(org.desklink.mobile.ui.compose.isolatedRun(name), style = DeskLinkType.paneTitle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text(
                            org.desklink.mobile.ui.compose.ltrRun(stringResource(R.string.terminal_on_desk_size, deskName, session.cols, session.rows)),
                            style = DeskLinkType.paneMeta.copy(fontFeatureSettings = "tnum"), color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis,
                        )
                        Box(Modifier.padding(top = 4.dp)) { PillLabel(pill, session.exitStatus) }
                    }
                    org.desklink.mobile.ui.compose.components.PaneButton(stringResource(R.string.terminals_open_terminal), onOpen)
                }
                val shown = stringResource(R.string.terminals_recent_output)
                if (liveClient != null && org.desklink.mobile.plugins.terminal.TerminalRoute.isRunning(session)) {
                    // The real terminal, keyed by session so picking another row attaches that one and leaves this.
                    androidx.compose.runtime.key(session.id) { org.desklink.mobile.plugins.terminal.LiveTerminalPane(liveClient, session.id, Modifier.weight(1f)) }
                } else {
                    Box(
                        Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(org.desklink.mobile.ui.compose.DeskLinkFixed.termBg).padding(horizontal = 16.dp, vertical = 14.dp)
                            .semantics { contentDescription = shown; liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
                    ) {
                        if (lines.isEmpty()) {
                            Text(stringResource(R.string.terminal_preview_open), style = DeskLinkType.monoPane, color = org.desklink.mobile.ui.compose.DeskLinkFixed.termFg.copy(alpha = 0.6f))
                        } else {
                            Column(Modifier.verticalScroll(rememberScrollState(), reverseScrolling = true)) {
                                lines.forEach { Text(org.desklink.mobile.ui.compose.components.termLine(org.desklink.mobile.ui.compose.ltrRun(it)), style = DeskLinkType.monoPane, color = org.desklink.mobile.ui.compose.DeskLinkFixed.termFg, softWrap = false, maxLines = 1) }
                            }
                        }
                    }
                }
            }
        }
    }
}
