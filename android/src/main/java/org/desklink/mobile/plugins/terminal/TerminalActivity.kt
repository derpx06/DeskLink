/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.DeskDialog
import android.content.ActivityNotFoundException
import org.desklink.mobile.helpers.DeskNames
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowLeft
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.edit
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.ui.SessionGate
import org.desklink.mobile.plugins.screen.SessionLiveNotification
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.DeskLinkTopAppBar
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.SessionPasswordDialog
import org.desklink.mobile.ui.compose.components.EmptyState
import org.desklink.mobile.ui.compose.components.Hairline
import org.desklink.mobile.ui.compose.components.LabelChip
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.PresenceDot
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.components.SessionPreview
import org.desklink.mobile.ui.compose.components.SessionPreviews
import org.desklink.mobile.ui.compose.components.TabularNumbers
import org.desklink.mobile.ui.compose.components.connectionStatsLabel
import org.desklink.mobile.ui.compose.components.rememberConnectionStats
import org.desklink.mobile.ui.compose.components.shimmer
import org.desklink.mobile.ui.compose.sessionPasswordLockedMessage
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.SessionPasswordDenial
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.desklink.mobile.webrtc.terminal.TerminalClientState
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalProtocol
import org.desklink.mobile.webrtc.terminal.TerminalSessionState

/**
 * One live terminal session on the paired desktop, full screen with a key bar. It lists nothing: the Terminals tab
 * is the one place sessions are listed, so an intent that names no session and asks for no new one goes there
 * ([TerminalRoute]), and so does leaving (back, End session, the shell exiting). All state that must survive
 * rotation lives in [TerminalClient], which the application owns.
 */
class TerminalActivity : AppCompatActivity() {
    private var deviceId: String = ""
    /** Looked up each time: the application owns the client, per device. */
    private val client: TerminalClient? get() = DeskLinkApplication.getInstance().terminalClient(deviceId)
    private var openId by mutableStateOf<String?>(null)

    /** A session to start and then show, until the client has made it ([TerminalRoute.Destination.New]). */
    private var starting by mutableStateOf<TerminalRoute.Destination.New?>(null)

    /** A create was sent for this screen; the id that comes back is its to show. Any other id is nobody's. */
    private var creating by mutableStateOf(false)
    private var createdAt = 0L

    /** The grid the terminal screen last had (rows, columns): a new session is made for it, not for 80x24. */
    private val remembered: Pair<Int, Int> get() = TerminalView.rememberedGrid(this, FALLBACK_ROWS, FALLBACK_COLS)
    private var resumed by mutableStateOf(false)

    /** The session screen without the app bar or the phone's status and navigation bars. */
    private var fullscreen by mutableStateOf(true)
    private val labels = mutableStateMapOf<String, String>()

    /** Recognised speech waiting to be typed into the open terminal. */
    private var dictated by mutableStateOf<String?>(null)
    private val dictation = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == RESULT_OK) {
            dictated = result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.ifEmpty { null }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        org.desklink.mobile.plugins.handoff.HandoffPlugin.opened(this, intent)
        deviceId = intent.getStringExtra(EXTRA_DEVICE_ID).orEmpty()
        val saved = savedInstanceState?.let {
            TerminalRoute.Saved(
                it.getString(STATE_DEVICE_ID), it.getString(STATE_OPEN_ID),
                if (it.getBoolean(STATE_STARTING)) TerminalRoute.Destination.New(it.getString(STATE_START_LAUNCHER), it.getString(STATE_START_CWD)) else null,
                it.getBoolean(STATE_CREATING),
            )
        }
        val destination = TerminalRoute.initial(saved, deviceId, fromIntent(intent))
        if (destination == TerminalRoute.Destination.Tab) return toTerminalsTab()
        val terminalClient = DeskLinkApplication.getInstance().terminalClient(deviceId)
        if (terminalClient == null) {
            DeskToast.show(this, R.string.terminal_device_unavailable, true)
            return toTerminalsTab()
        }
        show(destination)
        TerminalPalette.apply(
            (resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) == android.content.res.Configuration.UI_MODE_NIGHT_YES,
        )
        loadLabels()
        fullscreen = getSharedPreferences(LABEL_PREFS, MODE_PRIVATE).getBoolean(KEY_FULLSCREEN, true)
        SessionGate.check(this, deviceId, onOpen = {
            setContent {
                DeskLinkTheme(this) {
                    TerminalRoot(terminalClient)
                }
            }
        }, onDenied = ::finish)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        org.desklink.mobile.plugins.handoff.HandoffPlugin.opened(this, intent)
        if (intent.getStringExtra(EXTRA_DEVICE_ID).orEmpty() != deviceId) {
            client?.abandonCreate()
            // This screen is the other computer's from now on: nothing here would ever detach these.
            openId?.let { client?.leave(it, this) }
            client?.detachAll()
            recreate() // a notification for another computer: rebuilt for it (what was kept says which computer it was for)
        } else {
            when (val destination = fromIntent(intent)) {
                TerminalRoute.Destination.Tab -> toTerminalsTab()
                is TerminalRoute.Destination.New -> if (TerminalRoute.acceptNew(starting != null, creating)) show(destination)
                else -> show(destination)
            }
        }
    }

    private fun fromIntent(intent: Intent): TerminalRoute.Destination =
        TerminalRoute.decide(intent.getStringExtra(EXTRA_TERMINAL_ID), intent.getBooleanExtra(EXTRA_NEW, false), intent.getStringExtra(EXTRA_LAUNCHER), intent.getStringExtra(EXTRA_CWD))

    private fun show(destination: TerminalRoute.Destination) {
        when (destination) {
            is TerminalRoute.Destination.Session -> { openId = destination.id; creating = false }
            is TerminalRoute.Destination.New -> starting = destination
            TerminalRoute.Destination.Waiting -> creating = true
            TerminalRoute.Destination.Tab -> Unit
        }
    }

    /** Sends the create, and from now on the id that comes back is this screen's to show. */
    private fun createSession(client: TerminalClient, launcher: String?, cwd: String?) {
        if (client.state.value.link != TerminalLinkState.CONNECTED) {
            DeskToast.show(this, getString(R.string.terminal_needs_link, deskName()), true)
            return
        }
        // A second tap on "+" is the same wish, not a second terminal (an answer that never comes does not block the button for good).
        val now = android.os.SystemClock.elapsedRealtime()
        if (creating && now - createdAt < 3_000) return
        createdAt = now
        creating = true
        client.create(remembered.first, remembered.second, launcher?.let(::listOf), cwd)
    }

    /** The Terminals tab of the app, which this screen never duplicates; [message] is shown there. */
    private fun toTerminalsTab(message: String? = null) {
        if (isFinishing) return // already on its way (an End session and the session going are one leave)
        // Whatever was asked for and not shown is dropped: not resent after a password, not opened by the next screen.
        client?.abandonCreate()
        // The keyboard belongs to the terminal: left open, it covered the list with nothing to type in.
        WindowCompat.getInsetsController(window, window.decorView).hide(WindowInsetsCompat.Type.ime())
        // Opened over the app (not as its own task): Back just leaves, so the system's back animation shows the screen underneath.
        if (message != null || isTaskRoot) startActivity(org.desklink.mobile.ui.MainActivity.terminalsIntent(this, deviceId, message))
        finish()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(STATE_DEVICE_ID, deviceId)
        openId?.let { outState.putString(STATE_OPEN_ID, it) }
        starting?.let {
            outState.putBoolean(STATE_STARTING, true)
            outState.putString(STATE_START_LAUNCHER, it.launcher)
            outState.putString(STATE_START_CWD, it.cwd)
        }
        outState.putBoolean(STATE_CREATING, creating)
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        // Seen: the widget's "finished" badge goes.
        org.desklink.mobile.ui.surfaces.DeskSurfaces.clearFinished(this, deviceId)
        TerminalAttentionBadge.clear(deviceId)
    }

    override fun onPause() {
        resumed = false
        TerminalForeground.terminalId = null
        super.onPause()
    }

    override fun onDestroy() {
        // Leaving for good stops output; a rotation or a background stay keeps it flowing so
        // notifications still fire and the screen is current when the person returns.
        if (isFinishing && !isChangingConfigurations) {
            client?.abandonCreate()
            client?.detachAll()
            SessionLiveNotification.refresh(this, deviceId)
        }
        super.onDestroy()
    }

    private fun rememberFullscreen(on: Boolean) {
        fullscreen = on
        getSharedPreferences(LABEL_PREFS, MODE_PRIVATE).edit { putBoolean(KEY_FULLSCREEN, on) }
    }

    /** Swipe from an edge brings the bars back for a moment, as in the remote control. */
    private fun setSystemBarsHidden(hidden: Boolean) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        if (hidden) {
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    /** The recognizer activity owns the microphone, so this app needs no audio permission. */
    private fun dictate() {
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_PROMPT, getString(R.string.terminal_dictate_prompt))
        try {
            dictation.launch(intent)
        } catch (_: ActivityNotFoundException) {
            DeskToast.show(this, R.string.terminal_dictate_unavailable)
        }
    }

    private fun loadLabels() {
        val prefs = getSharedPreferences(LABEL_PREFS, MODE_PRIVATE)
        prefs.all.forEach { (key, value) ->
            if (key.startsWith("$deviceId/") && value is String) labels[key.removePrefix("$deviceId/")] = value
        }
    }

    private fun setLabel(id: String, label: String) {
        val trimmed = SessionPreviews.setLabel(this, deviceId, id, label)
        if (trimmed.isEmpty()) labels.remove(id) else labels[id] = trimmed
    }

    // ---- root ---------------------------------------------------------------------------------------

    @Composable
    private fun TerminalRoot(client: TerminalClient) {
        val state by client.state.collectAsState()
        val snackbar = remember { SnackbarHostState() }
        val current = openId
        val connected = state.link == TerminalLinkState.CONNECTED

        LaunchedEffect(Unit) { client.refresh() }
        // "New terminal" (the tab, a quick action, the palette): one session, started as soon as the list is known and open to
        // us, then shown. If it cannot be started the tab says why (not allowed, locked, an error), so it is not left hanging here.
        val request = starting
        LaunchedEffect(request, state.link, state.listLoaded, state.notAllowed, state.passwordNeeded) {
            if (request == null) return@LaunchedEffect
            when {
                state.notAllowed || state.passwordNeeded != null -> toTerminalsTab()
                connected && state.listLoaded -> {
                    starting = null
                    createSession(client, request.launcher, request.cwd)
                }
            }
        }
        // A link that went away took the create with it: "+" works again when it is back.
        LaunchedEffect(connected) { if (!connected && openId != null) creating = false }
        // Only while resumed: onPause clears it, and by a later frame the pane behind this screen may have set its own.
        LaunchedEffect(current, resumed) { if (resumed) TerminalForeground.terminalId = current }
        // The coral notification with End while this phone has terminals open.
        val attached = state.sessions.count { it.attached && !it.gone }
        LaunchedEffect(attached) { SessionLiveNotification.refresh(this@TerminalActivity, deviceId) }
        LaunchedEffect(state.createdId) {
            state.createdId?.let {
                // Only the session this screen asked for is shown; one left over from a screen that was left is dropped.
                if (creating) { creating = false; openId = it }
                client.consumeCreated()
            }
        }
        // Nothing came of a new terminal: the tab, with why, instead of a spinner for ever.
        LaunchedEffect(current == null) {
            if (current == null) {
                kotlinx.coroutines.delay(START_TIMEOUT_MS)
                toTerminalsTab(getString(R.string.terminal_start_timeout, deskName()))
            }
        }
        LaunchedEffect(state.error) {
            state.error?.let {
                val text = when (it) {
                    TerminalProtocol.ERROR_BAD_CWD -> getString(R.string.terminal_bad_cwd, deskName())
                    TerminalProtocol.ERROR_NOT_CONNECTED -> getString(R.string.terminal_input_not_sent, deskName())
                    else -> it
                }
                client.clearError()
                creating = false
                // Nothing to show yet (a session that could not be started): the tab, with the reason. Shown from the activity's
                // scope: clearing the error ends this effect, and took the message away with it.
                if (openId == null) toTerminalsTab(text) else lifecycleScope.launch { snackbar.showSnackbar(text) }
            }
        }
        // Ended from the desk: back to the Terminals tab, which the client is already refreshing. The
        // session is not attached again until the person opens it.
        LaunchedEffect(state.endedByComputer) {
            if (state.endedByComputer) {
                client.consumeEnded()
                leave(client, openId, TerminalRoute.Ending.ByComputer)
            }
        }
        // The shell exits, or the session goes, while it is open: the tab, and the reason.
        val session = state.sessions.firstOrNull { it.id == current }
        var wasRunning by remember(current) { mutableStateOf(false) }
        LaunchedEffect(current, session) {
            if (TerminalRoute.isRunning(session)) {
                wasRunning = true
            } else {
                TerminalRoute.ending(wasRunning, session)?.let { leave(client, current, it) }
            }
        }

        // Cancelled: the tab shows "Locked" until the person asks for the dialog again.
        var passwordDismissed by remember(state.passwordNeeded == null) { mutableStateOf(false) }

        if (current == null) {
            BackHandler { toTerminalsTab() }
            StartingScreen(connected, onBack = ::toTerminalsTab)
        } else {
            BackHandler { leave(client, current, null) }
            // Keyed: another session chip changes `current`, and the AndroidView's factory (the TerminalView bound to a
            // screen and a host) runs only once, so without a key the old session stayed on screen and got the typing.
            androidx.compose.runtime.key(current) { TerminalScreenUi(client, state, current, snackbar) }
        }

        val needed = state.passwordNeeded
        // A remembered password that the desk refuses is never offered again.
        LaunchedEffect(needed) { if (needed == SessionPasswordDenial.Wrong) SessionGate.forget(this@TerminalActivity, deviceId) }
        var typed by remember { mutableStateOf<String?>(null) }
        // The client keeps a password only once the computer took it.
        val taken = remember(state, typed) { typed != null && DeskLinkApplication.getInstance().sessionPassword(deviceId) == typed }
        SessionGate.OfferOnceAccepted(this@TerminalActivity, deviceId, typed, taken) { typed = null }
        if (needed != null && needed !is SessionPasswordDenial.Locked && !passwordDismissed) {
            SessionPasswordDialog(
                wrong = needed == SessionPasswordDenial.Wrong,
                onSubmit = { password ->
                    typed = password
                    client.unlock(password)
                },
                onDismiss = {
                    passwordDismissed = true
                    client.cancelUnlock()
                    leave(client, openId, null)
                },
            )
        }
    }

    /** Leaves the terminal for the Terminals tab, with what happened as the message there. */
    private fun leave(client: TerminalClient, id: String?, ending: TerminalRoute.Ending?) {
        id?.let { client.leave(it, this) }
        toTerminalsTab(
            when (ending) {
                null -> null
                TerminalRoute.Ending.Ended -> getString(R.string.terminal_snack_ended)
                TerminalRoute.Ending.ByComputer -> getString(R.string.terminal_ended_by_computer)
                is TerminalRoute.Ending.Exited -> if (ending.status == 0L) getString(R.string.terminal_snack_ended) else getString(R.string.terminal_snack_exited, ending.status)
            },
        )
    }

    private fun deskName(): String = DeskNames.of(deviceId)

    @Composable
    private fun agentName(title: String): String? = when (title) {
        TerminalProtocol.LAUNCHER_CLAUDE -> stringResource(R.string.terminal_launcher_claude)
        TerminalProtocol.LAUNCHER_CODEX -> stringResource(R.string.terminal_launcher_codex)
        else -> null
    }

    @Composable
    private fun ReconnectingBanner(dark: Boolean = false) {
        Surface(color = if (dark) TermBar else tokens.surface2, modifier = Modifier.fillMaxWidth()) {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp, color = if (dark) TermAccent else tokens.accent)
                Spacer(Modifier.size(12.dp))
                Text(stringResource(R.string.terminal_reconnecting), style = MaterialTheme.typography.bodyMedium, color = if (dark) TermIcon else tokens.textDim)
            }
        }
    }

    /** Starting a terminal for the Terminals tab: a moment of progress on the terminal's own black, then the session. */
    @Composable
    private fun StartingScreen(connected: Boolean, onBack: () -> Unit) {
        Box(Modifier.fillMaxSize().background(TermBg).safeDrawingPadding()) {
            Column(Modifier.fillMaxSize()) {
                TerminalHeader(
                    name = stringResource(R.string.terminal_new_terminal),
                    detail = listOf(deskName()),
                    status = if (connected) null else stringResource(R.string.terminal_status_reconnecting),
                    size = null,
                    backLabel = stringResource(R.string.terminal_back_to_sessions),
                    onBack = onBack,
                ) {}
                Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                    if (connected) {
                        CircularProgressIndicator(
                            color = TermAccent,
                            modifier = Modifier.semantics { contentDescription = getString(R.string.terminal_starting) },
                        )
                    } else {
                        // Nothing is being started while the computer is away: said, with no spinner (the screen goes back to the
                        // tab after START_TIMEOUT_MS, and a link that returns starts it by itself).
                        androidx.compose.material3.Text(
                            stringResource(R.string.terminals_disconnected_title, deskName()), color = TermAccent,
                            modifier = Modifier.padding(horizontal = 24.dp).semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
                        )
                    }
                }
            }
        }
    }

    // ---- terminal ------------------------------------------------------------------------------------------

    @OptIn(ExperimentalLayoutApi::class)
    @Composable
    private fun TerminalScreenUi(client: TerminalClient, state: TerminalClientState, id: String, snackbar: SnackbarHostState) {
        val context = LocalContext.current
        val session = state.sessions.firstOrNull { it.id == id }
        val connected = state.link == TerminalLinkState.CONNECTED
        val screen = remember(id) {
            (client.sink(id, remembered.first, remembered.second) as TerminalScreen).also { s ->
                // A screen made before the palette was set keeps the stock one until reset.
                s.withEmulator { it.mColors.reset() }
            }
        }
        DisposableEffect(id) {
            client.hold(id, this@TerminalActivity)
            onDispose { client.leave(id, this@TerminalActivity) }
        }
        var ctrl by remember { mutableStateOf(Sticky.OFF) }
        var alt by remember { mutableStateOf(Sticky.OFF) }
        var viewRef by remember { mutableStateOf<TerminalView?>(null) }
        var link by remember { mutableStateOf<String?>(null) }
        // The key bar's measured height: the snackbar sits above it, whatever the font size, the bar's rows or the window.
        var keyBarPx by remember { androidx.compose.runtime.mutableIntStateOf(0) }
        val hardKeys = hasHardKeyboard(androidx.compose.ui.platform.LocalConfiguration.current)
        var fitWidth by remember { mutableStateOf(context.getSharedPreferences("desklink_terminal_view", Context.MODE_PRIVATE).getBoolean("fit_width", false)) }
        var menu by remember { mutableStateOf(false) }
        var newSheet by rememberSaveable { mutableStateOf(false) }
        var endingOpen by rememberSaveable { mutableStateOf(false) }
        var composing by rememberSaveable { mutableStateOf(false) }
        var draft by rememberSaveable { mutableStateOf("") }
        val imeVisible = WindowInsets.isImeVisible
        val canDictate = remember { SpeechRecognizer.isRecognitionAvailable(context) }
        val resumes = rememberResumes()

        val host = remember(id) {
            object : TerminalView.Host {
                override fun send(bytes: ByteArray) = client.sendInput(id, bytes)

                override fun takeModifiers(): TerminalView.Modifiers {
                    val taken = TerminalView.Modifiers(ctrl.active, alt.active)
                    ctrl = ctrl.afterUse()
                    alt = alt.afterUse()
                    return taken
                }

                override fun onGridChanged(rows: Int, cols: Int) = client.attachOrResize(id, rows, cols)

                override fun onTap() {
                    if (!composing) viewRef?.showKeyboard()
                }

                override fun onFontSizeChanged(sizePx: Int) = Unit

                override fun onLinkTapped(url: String) { link = url }
            }
        }
        TerminalLinkDialog(link) { link = null }

        val name = labels[id] ?: session?.title?.let { agentName(it) ?: it.ifBlank { null } } ?: id.take(8)
        val rttMs = rememberConnectionStats(deviceId)?.roundTripTimeMs
        val subtitle = when {
            !connected -> stringResource(R.string.terminal_status_reconnecting)
            session == null || session.gone -> stringResource(R.string.terminal_chip_ended)
            session.exitStatus != null -> stringResource(R.string.terminal_chip_exited, session.exitStatus)
            else -> null
        }

        // Typed like the key bar's symbols, armed modifiers included, and never followed by Enter:
        // the person reads what was recognised before running it.
        val type = { text: String ->
            val m = host.takeModifiers()
            host.send(TerminalKeys.text(text, m.ctrl, m.alt))
        }
        /** A quick command or the compose bar: the text, then Enter. Several lines go as one paste. */
        val run = { text: String ->
            host.send(if ('\n' in text) screen.pasteBytes(text) else TerminalKeys.text(text))
            host.send(byteArrayOf('\r'.code.toByte()))
        }
        LaunchedEffect(dictated) {
            dictated?.let {
                dictated = null
                if (composing) draft += it else type(it)
            }
        }

        org.desklink.mobile.ui.compose.components.DarkSystemBars()
        DisposableEffect(fullscreen) {
            setSystemBarsHidden(fullscreen)
            onDispose { setSystemBarsHidden(false) }
        }

        Box(Modifier.fillMaxSize().background(TermBg).safeDrawingPadding()) {
            Column(Modifier.fillMaxSize()) {
                TerminalHeader(
                    name = name,
                    detail = listOfNotNull(session?.cwd?.takeIf { it.isNotBlank() }, deskName(), rttMs?.takeIf { subtitle == null }?.let { stringResource(R.string.home_meta_rtt, it.toInt()) }),
                    status = subtitle,
                    size = session?.takeIf { it.cols > 0 && it.rows > 0 }?.let { stringResource(R.string.terminal_session_size, it.cols, it.rows) },
                    backLabel = stringResource(R.string.terminal_back_to_sessions),
                    onBack = { leave(client, id, null) },
                ) {
                    Box {
                        IconButton(onClick = { menu = true }, modifier = Modifier.size(48.dp)) {
                            Icon(painterResource(R.drawable.sym_more_vert), contentDescription = stringResource(R.string.terminal_session_options, name), tint = TermIcon)
                        }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            // Shown when the session is not receiving output and nothing is about to change that.
                            if (connected && !state.notAllowed && session != null && !session.gone && !session.wanted && !session.attached && session.exitStatus == null) {
                                DropdownMenuItem(text = { Text(stringResource(R.string.terminal_reattach)) }, onClick = { menu = false; client.reattach(id) })
                            }
                            DropdownMenuItem(
                                text = { Text(stringResource(if (fullscreen) R.string.terminal_show_system_bars else R.string.remote_fullscreen)) },
                                onClick = { menu = false; rememberFullscreen(!fullscreen) },
                            )
                            if (session?.deskWindow == true) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(if (session.phoneSize) R.string.terminal_use_desk_size else R.string.terminal_use_phone_size)) },
                                    onClick = { menu = false; client.claimSize(id, !session.phoneSize) },
                                )
                            }
                            if (session?.mine == true) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(if (session.isPublic) R.string.terminal_make_private else R.string.terminal_make_public)) },
                                    enabled = connected,
                                    onClick = { menu = false; client.setPublic(id, !session.isPublic) },
                                )
                            }
                            DropdownMenuItem(
                                text = { Text(stringResource(if (fitWidth) R.string.terminal_actual_size else R.string.terminal_fit_width)) },
                                onClick = { menu = false; fitWidth = !fitWidth; viewRef?.fitWidth = fitWidth },
                            )
                            DropdownMenuItem(text = { Text(stringResource(R.string.terminal_paste)) }, onClick = { menu = false; paste(context, screen, host, snackbar) })
                            DropdownMenuItem(text = { Text(stringResource(R.string.terminal_rename)) }, onClick = { menu = false; renamingOpen = id })
                            DropdownMenuItem(text = { Text(stringResource(R.string.terminal_close_session)) }, enabled = connected, onClick = { menu = false; endingOpen = true })
                        }
                    }
                }
                Box(Modifier.fillMaxWidth().height(1.dp).background(TermEdge))
                SessionChips(state, id, { s -> labels[s.id] ?: agentName(s.title) ?: s.title.ifBlank { s.id.take(8) } }, onPick = { other -> client.leave(id, this@TerminalActivity); openId = other }, onNew = { createSession(client, null, null) }, onNewMore = { newSheet = true })
                if (state.notAllowed) {
                    Surface(color = MaterialTheme.colorScheme.errorContainer, modifier = Modifier.fillMaxWidth()) {
                        Text(stringResource(R.string.terminal_not_allowed_message), modifier = Modifier.padding(12.dp), style = MaterialTheme.typography.bodyMedium)
                    }
                    // The one action: ask the computer to turn it on (asks.json terminalAccess).
                    val desk = remember(deviceId) { DeskLinkApplication.getInstance().getDevice(deviceId) }
                    org.desklink.mobile.ui.compose.components.AskOnComputer(
                        desk?.getPlugin(org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin::class.java), desk?.name.orEmpty(), "terminalAccess",
                    )
                } else if (!connected) {
                    ReconnectingBanner(dark = true)
                }
                AndroidView(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        // The view scrolls its own content: without a clip it paints over the header.
                        .clipToBounds()
                        .background(TermBg)
                        .padding(horizontal = 8.dp),
                    factory = { ctx ->
                        TerminalView(ctx, host).also { view ->
                            view.attach(screen)
                            viewRef = view
                            // ponytail: checked as the view opens; a keyboard connected later is focused by the first tap.
                            if (hasHardKeyboard(ctx.resources.configuration)) view.post { view.requestFocus() }
                        }
                    },
                )
                if (composing) {
                    // F6: the synced snippets, one tap into the draft.
                    val notesRevision by org.desklink.mobile.plugins.notes.NotesStore.revision.collectAsState()
                    val snippets = remember(notesRevision) { org.desklink.mobile.plugins.notes.NotesStore.snippets(context).take(30) }
                    if (snippets.isNotEmpty()) SnippetChips(snippets) { draft = (draft + it).take(MAX_PASTE_CHARS) }
                }
                if (composing) ComposeBar(draft, { draft = it }, enabled = connected) {
                    if (draft.isNotEmpty()) {
                        run(draft)
                        draft = ""
                    }
                }
                // A hardware keyboard has the keys: the soft key bar goes, and the terminal gets its height.
                if (!hardKeys) Box(Modifier.onSizeChanged { keyBarPx = it.height }) {
                    KeyBar(
                        ctrl = ctrl,
                        alt = alt,
                        imeVisible = imeVisible,
                        composing = composing,
                        onCompose = { composing = !composing; if (!composing) viewRef?.showKeyboard() },
                        onCtrl = { ctrl = ctrl.tap() },
                        onCtrlLong = { ctrl = ctrl.longPress() },
                        onAlt = { alt = alt.tap() },
                        onAltLong = { alt = alt.longPress() },
                        onKey = { keyCode ->
                            val cursorApp = screen.withEmulator { it.isCursorKeysApplicationMode }
                            val m = host.takeModifiers()
                            TerminalKeys.key(keyCode, ctrl = m.ctrl, alt = m.alt, cursorApp = cursorApp)?.let(host::send)
                        },
                        onArrow = { keyCode ->
                            // Modifiers are taken once per press: a held Ctrl+← repeats as Ctrl+←.
                            val m = host.takeModifiers()
                            val send = {
                                val cursorApp = screen.withEmulator { it.isCursorKeysApplicationMode }
                                TerminalKeys.key(keyCode, ctrl = m.ctrl, alt = m.alt, cursorApp = cursorApp)?.let(host::send)
                                Unit
                            }
                            send
                        },
                        onText = type,
                        onRaw = host::send,
                        onMic = if (canDictate) ::dictate else null,
                        onPaste = { paste(context, screen, host, snackbar) },
                        onKeyboard = {
                            viewRef?.let { view ->
                                // Asked of the window at click time: the composed value lags on older Android.
                                val shown = ViewCompat.getRootWindowInsets(view)?.isVisible(WindowInsetsCompat.Type.ime()) ?: imeVisible
                                if (shown) view.hideKeyboard() else view.showKeyboard()
                            }
                        },
                    )
                }
            }
            SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).padding(bottom = with(androidx.compose.ui.platform.LocalDensity.current) { (if (hardKeys) 0 else keyBarPx).toDp() } + 16.dp))
        }
        if (newSheet) NewTerminalSheet(deskName(), state.folders, onDismiss = { newSheet = false }) { launcher, cwd -> newSheet = false; createSession(client, launcher, cwd) }
        renamingOpen?.let { renameId ->
            TerminalRenameDialog(
                initial = labels[renameId].orEmpty(),
                onDismiss = { renamingOpen = null },
                onConfirm = { setLabel(renameId, it); renamingOpen = null },
            )
        }
        // End session: the shell stops on the computer, and the Terminals tab says so.
        if (endingOpen) EndSessionDialog(onDismiss = { endingOpen = false }) {
            endingOpen = false
            client.close(id)
            leave(client, id, TerminalRoute.Ending.Ended)
        }
    }

    private var renamingOpen by mutableStateOf<String?>(null)

    @Composable
    private fun rememberResumes(): Int {
        var resumes by remember { mutableIntStateOf(0) }
        LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { resumes++ }
        return resumes
    }

    private fun paste(context: Context, screen: TerminalScreen, host: TerminalView.Host, snackbar: SnackbarHostState) {
        TerminalView.pasteClipboard(context, screen, host::send)?.let { lifecycleScope.launch { snackbar.showSnackbar(getString(it)) } }
    }

    companion object {
        const val EXTRA_DEVICE_ID = "deviceId"
        const val EXTRA_TERMINAL_ID = "terminalId"

        /** Start a session ([EXTRA_LAUNCHER], in [EXTRA_CWD]) as soon as the list is up, and show it. Without this or [EXTRA_TERMINAL_ID] the activity shows nothing: it goes to the Terminals tab. */
        const val EXTRA_NEW = "newTerminal"
        const val EXTRA_LAUNCHER = "launcher"
        const val EXTRA_CWD = "cwd"

        private const val STATE_OPEN_ID = "openTerminalId"
        private const val STATE_DEVICE_ID = "openTerminalDevice"
        private const val STATE_STARTING = "startingTerminal"
        private const val STATE_START_LAUNCHER = "startingLauncher"
        private const val STATE_START_CWD = "startingCwd"
        private const val STATE_CREATING = "creatingTerminal"

        /** How long a new terminal may take before the screen gives up and says so on the tab. */
        private const val START_TIMEOUT_MS = 10_000L
        private const val LABEL_PREFS = org.desklink.mobile.helpers.PerPeerState.LABELS
        private const val KEY_FULLSCREEN = "/fullscreen"
        private const val FALLBACK_ROWS = 24
        private const val FALLBACK_COLS = 80

        /** Bigger than any reasonable paste; keeps one tap from queueing megabytes onto the channel. */
        internal const val MAX_PASTE_CHARS = 100_000

        fun intent(context: Context, deviceId: String, newTerminal: Boolean = false, launcher: String? = null, cwd: String? = null): Intent =
            Intent(context, TerminalActivity::class.java).putExtra(EXTRA_DEVICE_ID, deviceId).apply {
                if (newTerminal) putExtra(EXTRA_NEW, true)
                launcher?.let { putExtra(EXTRA_LAUNCHER, it) }
                cwd?.let { putExtra(EXTRA_CWD, it) }
            }
    }
}

/**
 * The 16 ANSI colors, tuned for DeskLink's terminal black: the prompt green is the brand mint, the
 * cursor coral. Applied to Termux's shared scheme, which every new emulator copies.
 */
internal object TerminalPalette {
    private val colors = mapOf(
        "foreground" to "#e6e6e6",
        "cursor" to "#ff7a62",
        "color0" to "#2a2e37", "color8" to "#5c6370",
        "color1" to "#ff6b6b", "color9" to "#ff8787",
        "color2" to "#34d1a0", "color10" to "#5fe0b8",
        "color3" to "#ffc24d", "color11" to "#ffd47a",
        "color4" to "#6e8cff", "color12" to "#93a9ff",
        "color5" to "#c394e8", "color13" to "#d2acf0",
        "color6" to "#5cc8d6", "color14" to "#86d9e3",
        "color7" to "#c7cbd3", "color15" to "#f2f3f5",
    )

    /** [dark]: the app's theme; the terminal black is a shade deeper there. */
    fun apply(dark: Boolean) {
        @Suppress("UNUSED_VARIABLE") val unused = dark
        val background = "#0e0f11"
        com.termux.terminal.TerminalColors.COLOR_SCHEME.updateWith(java.util.Properties().apply { putAll(colors + ("background" to background)) })
    }
}



/**
 * The session header of the design: back, the `>_` badge, the name over "folder · computer · status", the size in mono and the menu
 * ([menu] draws the button and its dropdown). The status line is a live region, so a reconnect or an exit is announced; the round trip in the detail is not.
 */
@Composable
internal fun TerminalHeader(name: String, detail: List<String>, status: String?, size: String?, backLabel: String, onBack: () -> Unit, menu: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 4.dp, end = 2.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        IconButton(onClick = onBack, modifier = Modifier.size(48.dp)) {
            Icon(painterResource(R.drawable.sym_arrow_back), contentDescription = backLabel, tint = TermText)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            // Name and detail read as one item and are not live: the detail carries the round trip, refreshed every 2 s.
            Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(1.dp)) {
                Text(org.desklink.mobile.ui.compose.isolatedRun(name), fontFamily = MonoFamily, style = DeskLinkType.section, color = TermText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(org.desklink.mobile.ui.compose.detailLine(detail), fontFamily = MonoFamily, style = DeskLinkType.micro, color = TermDim, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            }
            // Reconnecting, ended, exited: a line of its own, so a long folder never pushes it out of sight, and the only live part.
            status?.let { Text(it, style = DeskLinkType.metaSmall, color = TermCoralText, maxLines = 2, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
        }
        // At the largest text sizes the grid size is dropped: it squeezed the name and the status into a word per line.
        size?.takeIf { androidx.compose.ui.platform.LocalDensity.current.fontScale < org.desklink.mobile.ui.compose.TextScale.HUGE }?.let { Text(org.desklink.mobile.ui.compose.ltrRun(it), fontFamily = MonoFamily, style = DeskLinkType.micro, color = TermDim, maxLines = 1) }
        menu()
    }
}
