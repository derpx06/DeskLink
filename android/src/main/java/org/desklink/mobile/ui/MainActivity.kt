/*
 * SPDX-FileCopyrightText: 2023 Albert Vaca Cintora <albertvaka@gmail.com>
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/

package org.desklink.mobile.ui

import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.surfaces.DeskSurfaces
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.extensions.isReadable
import org.desklink.mobile.extensions.getParcelableCompat
import android.Manifest
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.content.SharedPreferences
import android.content.SharedPreferences.OnSharedPreferenceChangeListener
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import android.util.Log
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.animation.AnimatedContent
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Snackbar
import org.desklink.mobile.ui.compose.components.showUndo
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.size
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.preference.PreferenceManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import org.apache.commons.lang3.ArrayUtils
import org.desklink.mobile.BackgroundService
import org.desklink.mobile.BuildConfig
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin
import org.desklink.mobile.plugins.mprisreceiver.MprisReceiverPlugin
import org.desklink.mobile.Device
import org.desklink.mobile.PairingHandler.PairState
import org.desklink.mobile.QrPairing
import org.desklink.mobile.R
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.mousepad.MousePadActivity
import org.desklink.mobile.plugins.notifications.NotificationsPlugin
import org.desklink.mobile.plugins.screen.PhoneScreenCaptureService
import org.desklink.mobile.plugins.screen.SessionLiveNotification
import org.desklink.mobile.plugins.share.SharePlugin
import org.desklink.mobile.plugins.share.ShareDestination
import org.desklink.mobile.plugins.share.PreviewKind
import org.desklink.mobile.plugins.share.TransferHistory
import org.desklink.mobile.plugins.share.TransferProgress
import org.desklink.mobile.plugins.share.TransferRecord
import org.desklink.mobile.plugins.share.previewKind
import org.desklink.mobile.ui.compose.screen.transfers.ImageViewer
import org.desklink.mobile.ui.compose.screen.transfers.LiveTransfer
import org.desklink.mobile.ui.compose.screen.transfers.TransferActions
import org.desklink.mobile.ui.compose.screen.transfers.VideoViewer
import org.desklink.mobile.plugins.terminal.TerminalActivity
import org.desklink.mobile.ui.about.EasterEggActivity
import org.desklink.mobile.ui.about.LicensesActivity
import org.desklink.mobile.ui.about.aboutReportDetails
import org.desklink.mobile.ui.about.getApplicationAboutData
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.components.rememberConnectionStats
import org.desklink.mobile.ui.compose.screen.about.AboutScreen
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.ui.compose.screen.home.HomeModel
import org.desklink.mobile.ui.compose.screen.home.HomeScreen
import org.desklink.mobile.ui.compose.screen.pairing.NearbyComputer
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeScreen
import org.desklink.mobile.ui.compose.screen.pairing.PairCodeState
import org.desklink.mobile.ui.compose.screen.pairing.PairStage
import org.desklink.mobile.ui.compose.screen.pairing.ScanScreen
import org.desklink.mobile.ui.compose.screen.pairing.WelcomeScreen
import org.desklink.mobile.ui.compose.screen.onboarding.FirstRun
import org.desklink.mobile.ui.compose.screen.onboarding.ForgetLeftRoutes
import org.desklink.mobile.ui.compose.screen.onboarding.PairingStack
import org.desklink.mobile.ui.compose.screen.onboarding.OnboardingRoute
import org.desklink.mobile.ui.compose.screen.onboarding.StayConnectedRoute
import org.desklink.mobile.ui.compose.screen.onboarding.FinishSetupCard
import org.desklink.mobile.ui.compose.screen.onboarding.finishSetupRows
import org.desklink.mobile.ui.compose.screen.onboarding.hasChecklistWork
import org.desklink.mobile.ui.compose.screen.onboarding.rememberAllowAll
import org.desklink.mobile.ui.compose.screen.settings.PermissionNeeds
import org.desklink.mobile.ui.compose.screen.settings.permissionRows
import org.desklink.mobile.ui.compose.screen.settings.rememberPermissionAsker
import org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick
import org.desklink.mobile.ui.compose.screen.onboarding.needsStayConnected
import org.desklink.mobile.ui.compose.screen.settings.DeskSettings
import org.desklink.mobile.ui.compose.screen.settings.SettingsActions
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.screen.settings.SettingsTab
import org.desklink.mobile.ui.compose.screen.settings.waitingPermissions
import org.desklink.mobile.ui.compose.screen.settings.missingPermissionTitles
import org.desklink.mobile.ui.compose.screen.tabs.FilesTab
import org.desklink.mobile.ui.compose.screen.tabs.NotesTab
import org.desklink.mobile.ui.compose.screen.tabs.TerminalsTab
import org.desklink.mobile.ui.compose.shell.AppTab
import org.desklink.mobile.ui.compose.shell.QuickAction
import org.desklink.mobile.ui.compose.shell.TabBadges
import org.desklink.mobile.ui.compose.shell.TabBarHeight
import org.desklink.mobile.ui.compose.shell.TabNav
import org.desklink.mobile.ui.compose.shell.TabsShell
import org.desklink.mobile.ui.compose.shell.filesBadge
import org.desklink.mobile.ui.compose.shell.isWide
import org.desklink.mobile.ui.compose.extensions.device.toUiModel
import org.desklink.mobile.plugins.folders.BucketEngine
import org.desklink.mobile.plugins.folders.BucketUi
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.terminal.TerminalAttentionBadge
import androidx.compose.runtime.collectAsState
import org.desklink.mobile.ui.compose.screen.settings.showPluginPermission
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.shown

private const val STORAGE_LOCATION_CONFIGURED = 2020
private const val STATE_STACK = "stack" // Saved only in onSaveInstanceState
private const val STATE_TABS = "tabs"
private const val STATE_NOTE = "note"
private const val STATE_NOTES_SEGMENT = "notesSegment"
private const val STATE_SELECTED_DEVICE = "selected_device" // Saved persistently in preferences
private const val REFRESH_MS = 1_000L
private const val PULSE_FLOOR_MS = 250L

/** System queries (the shade, permissions) are refreshed every this many refreshes, not every second. */
private const val SLOW_EVERY = 5

/**
 * One Compose root. With a paired computer it is the tab shell (Home, Files, Notes, Terminals, Settings: [nav]
 * keeps a back stack per tab); pairing, the viewer and the like are pushed full screen on a small back stack
 * of route strings. Both survive rotation and process death. The terminal and the desk screen are their own
 * activities.
 */
class MainActivity : AppCompatActivity(), OnSharedPreferenceChangeListener {
    private val stack = mutableStateListOf<String>()

    /** The tabs: which is showing and each one's own back stack. */
    private var nav = TabNav()

    /** The note being edited in the Notes tab: an id, `NotesActivity.NEW`, or null for the list. */
    private val notesEditing = mutableStateOf<String?>(null)

    /** Opened from a widget, shortcut or notification straight onto [landingTab]: Back at that tab's root leaves the app instead of going Home. */
    private var landingTab: AppTab? = null

    private var lastLookingMessageAt = -LOOKING_MESSAGE_EVERY_MS

    /** A segment of the Notes tab asked for from outside (the clipboard tile's long-press: Snippets); the tab takes it and clears it. */
    private var notesSegment by mutableStateOf<Int?>(null)

    /** Bumped by the Home tab's long-press: opens the computers sheet. */
    private var computersRequest by mutableIntStateOf(0)

    /** Counts links into Settings (a notice, a Home step): a link to a part that is already open scrolls to it again. */
    private var settingsLinks by mutableIntStateOf(0)
    private val bucketUi by lazy { BucketUi(this) }
    private val notesUi by lazy { NotesUi(this, notesEditing, undoable = ::showUndo) }
    private var selectedId by mutableStateOf<String?>(null)
    private var tick by mutableIntStateOf(0)

    /** Bumped every [SLOW_EVERY] refreshes; a plain field (not state): it re-keys the system queries when a refresh draws. */
    private var slowRound = 0

    /** The last system-query results Home shows, per round; part of [homeStamp]. */
    private var slowFacts: Any? = null
    private var slowFactsRound = -1

    /**
     * What Home's tab shows, as one comparable value, so an idle Home is not redrawn every second
     * ([RefreshGate]); null on every other screen, which keeps the plain one-second refresh.
     * Covers everything the tick re-reads for Home: the paired list, the computer's asks, and
     * [HomeModel.build] (connection, transfer, live sessions, media, offers, ...). The history and
     * the bucket are observable state already. It relies on two builds of an unchanged Home being
     * equal (HomeState is data classes all the way down, built without the wall clock: pinned by
     * HomeStateStableTest); a field that changed every build would only bring the old redraw back.
     */
    private fun homeStamp(paired: List<Device>): Any? {
        if (stack.lastOrNull() != HOME || nav.selected != AppTab.HOME) return null
        val device = paired.firstOrNull { it.deviceId == selectedId } ?: paired.firstOrNull() ?: return null
        if (slowFactsRound != slowRound) {
            slowFactsRound = slowRound
            slowFacts = waitingPermissions(this, device.name) to HomeModel.deskNotificationCount(this, device)
        }
        return listOf(
            paired.map { it.deviceId to it.name },
            org.desklink.mobile.plugins.desksettings.Asks.waiting(),
            org.desklink.mobile.plugins.permissions.FixPrompts.waiting(),
            HomeModel.build(this, device, paired),
            slowFacts,
        )
    }
    private val snackbar = SnackbarHostState()

    /** The update sheet and the Settings controls (docs/UPDATES.md): shown only on a launcher open, and never over anything else. */
    private val updateUi by lazy { org.desklink.mobile.ui.compose.update.UpdateUi(applicationContext, lifecycleScope, ::updateBlocked) }

    /**
     * Anything else is up: the tour or setup, a screen other than Home, a dialog or a permission step, a pairing waiting, a computer's
     * ask. The update sheet skips that open and is not retried until the next one.
     */
    private fun updateBlocked(): Boolean = !onboardingSeen || stack.lastOrNull() != HOME || nav.selected != AppTab.HOME || qrConflict != null ||
        org.desklink.mobile.plugins.desksettings.Asks.waiting().isNotEmpty() || org.desklink.mobile.plugins.permissions.FixPrompts.waiting().isNotEmpty() ||
        supportFragmentManager.fragments.any { it is androidx.fragment.app.DialogFragment } ||
        DeskLinkApplication.getInstance().devices.values.any { it.pairStatus == PairState.RequestedByPeer || it.pairStatus == PairState.Requested }
    private var knownPaired: Set<String>? = null
    private val defaultPrefs: SharedPreferences by lazy { PreferenceManager.getDefaultSharedPreferences(applicationContext) }

    /** Whether the welcome has been seen (or the person had paired before it existed): a default-preferences key. */
    private var onboardingSeen by mutableStateOf(false)
    private val selection: SharedPreferences by lazy { applicationContext.getSharedPreferences("stored_menu_selection", MODE_PRIVATE) } // the application context has the path cached (no main-thread disk check)

    override fun onCreate(savedInstanceState: Bundle?) {
        // The launch splash (Theme.DeskLink.Starting): up from the tap, before this process draws anything.
        val splash = installSplashScreen()
        // Transparent bars, and no system scrim: with the default style Android 10+ paints a translucent dark/light band
        // (contrast enforcement) over the bottom of the window, which showed as a strip under the floating tab bar.
        enableEdgeToEdge(
            androidx.activity.SystemBarStyle.auto(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT),
            androidx.activity.SystemBarStyle.auto(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT),
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) window.isNavigationBarContrastEnforced = false
        super.onCreate(savedInstanceState)
        if (!intent.isReadable()) return finish()
        DeviceHelper.initializeDeviceId(this)

        // Registered before reading the name: reading it can start a fetch that writes it.
        PreferenceManager.getDefaultSharedPreferences(applicationContext).registerOnSharedPreferenceChangeListener(this)
        // A peer's permissions changed (it reported): every screen that reads the effective view follows at once, not on the next second.
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                org.desklink.mobile.plugins.permissions.PeerPermissions.all.drop(1).collect { tick++ }
            }
        }
        DeviceHelper.getDeviceName(this)
        onboardingSeen = FirstRun.seen(defaultPrefs)

        selectedId = savedInstanceState?.getString(STATE_SELECTED_DEVICE) ?: selection.getString(STATE_SELECTED_DEVICE, null)
        stack.addAll(savedInstanceState?.getStringArrayList(STATE_STACK)?.takeIf { it.isNotEmpty() } ?: listOf(HOME))
        savedInstanceState?.getStringArrayList(STATE_TABS)?.let { nav = TabNav.restore(it) }
        notesEditing.value = savedInstanceState?.getString(STATE_NOTE)
        if (savedInstanceState?.containsKey(STATE_NOTES_SEGMENT) == true) notesSegment = savedInstanceState.getInt(STATE_NOTES_SEGMENT)
        // Android ended the app: the scan is gone, so a restored scan screen goes back to where it began. A rotation keeps it.
        val scan = androidx.lifecycle.ViewModelProvider(this)[QrScanHolder::class.java]
        if (savedInstanceState != null && !scan.kept) while (stack.size > 1 && stack.last() == SCAN) stack.removeAt(stack.lastIndex)
        scan.kept = true
        if (savedInstanceState == null) handleIntent(intent)

        // On a cold start it stays while the paired computer is looked for, [FirstRun.SPLASH_MAX_MS] at most, so Home does not
        // open on "not connected" for a computer about to answer. Never on a rotation or a warm start.
        if (savedInstanceState == null && coldStart) {
            val until = SystemClock.elapsedRealtime() + FirstRun.SPLASH_MAX_MS
            splash.setKeepOnScreenCondition {
                val paired = HomeModel.pairedDevices()
                val device = paired.firstOrNull { it.deviceId == selectedId } ?: paired.firstOrNull()
                FirstRun.showSplash(true, device?.name, device?.isReachable == true, SystemClock.elapsedRealtime() >= until)
            }
        }
        coldStart = false
        // A short fade into the app ("Remove animations" makes it a cut: the animator scale is 0).
        splash.setOnExitAnimationListener { view ->
            view.view.animate().alpha(0f).setDuration(160).withEndAction(view::remove).start()
        }
        setContent { DeskLinkTheme(this) { Root(); org.desklink.mobile.ui.compose.components.PrimerHost() } }
        // A launcher launch in a new instance is an "open": not a rotation, a share, a QR or deep link, a notification or the service.
        if (org.desklink.mobile.update.UpdateOpenCoordinator.isLauncherOpen(intent.action, intent.categories, savedInstanceState != null)) {
            updateUi.onOpen(org.desklink.mobile.update.UpdateOpenCoordinator.newOpenId())
        }
        if (BuildConfig.DEBUG && savedInstanceState == null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) logFirstFrame()

        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                val gate = RefreshGate()
                var round = 0
                while (true) {
                    val paired = HomeModel.pairedDevices()
                    reconcile(paired)
                    if (round++ % SLOW_EVERY == 0) slowRound++
                    if (gate.next(homeStamp(paired))) tick++
                    // The next round at once when something changed (a pulse), but never faster than every 250 ms; else every second.
                    delay(PULSE_FLOOR_MS)
                    kotlinx.coroutines.withTimeoutOrNull(REFRESH_MS - PULSE_FLOOR_MS) { org.desklink.mobile.ui.surfaces.HomePulse.channel.receive() }
                }
            }
        }
        // Nothing is asked up front: Notifications and the rest are offered, one tap each, on the checklist after pairing and in Settings.
    }

    /** Debug: the time from the process starting to the first frame drawn (the number the W7 target is measured by). */
    @androidx.annotation.RequiresApi(Build.VERSION_CODES.N)
    private fun logFirstFrame() {
        val decor = window.decorView
        decor.viewTreeObserver.addOnPreDrawListener(object : android.view.ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                decor.viewTreeObserver.removeOnPreDrawListener(this)
                decor.post {
                    val ms = android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime()
                    Log.i("DeskLink/Startup", "first frame $ms ms after the process started")
                }
                return true
            }
        })
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (!intent.isReadable()) return
        setIntent(intent)
        // A long-press on the clipboard tile while this activity is already up arrives here, not in onCreate.
        if (clipboardTileLongPress(intent)) {
            openSnippets()
            return
        }
        handleIntent(intent)
    }

    private fun clipboardTileLongPress(intent: Intent): Boolean = isClipboardTileLongPress(intent)

    private fun openSnippets() {
        resetTo(HOME)
        nav.select(AppTab.NOTES)
        notesSegment = NOTES_SEGMENT_SNIPPETS
    }

    /** Launcher, notifications and shortcuts: which computer, and the pairing screen if one waits. */
    private fun handleIntent(intent: Intent) {
        when {
            // Debug builds only: opens the first-run welcome over whatever is showing, touching no stored data,
            // so it can be seen on a real device: adb shell am start -n org.desklink.mobile.debug/org.desklink.mobile.ui.MainActivity --ez desklink.debug.welcome true
            BuildConfig.DEBUG && intent.getBooleanExtra(EXTRA_DEBUG_WELCOME, false) -> { resetTo(HOME); push(ONBOARDING) }
            // Long-press on the clipboard tile: the Snippets of the Notes tab (F6), not the home screen.
            clipboardTileLongPress(intent) -> openSnippets()
            // The note editor closed, or was started with no note: the Notes tab is the one list of notes.
            intent.getBooleanExtra(EXTRA_OPEN_NOTES, false) -> {
                resetTo(HOME)
                nav.select(AppTab.NOTES)
                notesEditing.value = null
                landingTab = AppTab.NOTES
                if (intent.getBooleanExtra(EXTRA_SNIPPETS, false)) notesSegment = NOTES_SEGMENT_SNIPPETS
            }
            // Launcher shortcuts (long-press the icon).
            intent.action == ACTION_NEW_NOTE -> {
                resetTo(HOME)
                nav.select(AppTab.NOTES)
                landingTab = AppTab.NOTES
                notesEditing.value = org.desklink.mobile.plugins.notes.NotesActivity.fresh()
            }
            // The Notes widget: "" is the list, an id is that note. Navigation only.
            intent.hasExtra(EXTRA_NOTE_ID) -> {
                val noteId = intent.getStringExtra(EXTRA_NOTE_ID).orEmpty()
                resetTo(HOME)
                nav.select(AppTab.NOTES)
                landingTab = AppTab.NOTES
                notesEditing.value = null // a widget tap for the list must not leave an older editor open
                if (noteId.isNotEmpty() && org.desklink.mobile.plugins.notes.NotesStore.note(this, noteId) != null) notesEditing.value = noteId
            }
            intent.action == ACTION_ADD_TO_BUCKET -> startActivity(org.desklink.mobile.plugins.folders.BucketActivity.intent(this, selectedId))
            intent.hasExtra(FLAG_FORCE_OVERVIEW) -> { resetTo(HOME); nav.select(AppTab.HOME) }
            // "Open the terminals" from anywhere (the widget, a closed or ended session, an old shortcut): the Terminals tab is the one list.
            intent.getBooleanExtra(EXTRA_OPEN_TERMINALS, false) -> {
                intent.getStringExtra(EXTRA_DEVICE_ID)?.takeIf { DeskLinkApplication.getInstance().getDevice(it)?.isPaired == true }?.let(::select)
                resetTo(HOME)
                nav.select(AppTab.TERMINALS)
                takeTerminalsMessage()?.let(::showMessage)
            }
            // A Settings page asked for from outside (the desk screen's settings button): the tab, on that page.
            intent.hasExtra(EXTRA_SETTINGS_PAGE) -> {
                val page = intent.getStringExtra(EXTRA_SETTINGS_PAGE)
                // A notice about one computer lands on that computer's page.
                intent.getStringExtra(EXTRA_DEVICE_ID)?.takeIf { DeskLinkApplication.getInstance().getDevice(it)?.isPaired == true }?.let(::select)
                resetTo(HOME)
                nav.reset(AppTab.SETTINGS)
                settingsLinks++
                SettingsPage.canonical(page)?.takeIf { SettingsPage.groupOf(it) != null }?.let { nav.push(AppTab.SETTINGS, it) }
                nav.select(AppTab.SETTINGS)
            }
            intent.hasExtra(EXTRA_DEVICE_ID) -> {
                val id = intent.getStringExtra(EXTRA_DEVICE_ID) ?: return
                // Navigation only. This activity is exported, so it never acts on pairing itself:
                // accepting and rejecting go through the non-exported PairingActionReceiver or the
                // pairing screen's own buttons.
                if (intent.getStringExtra(PAIR_REQUEST_STATUS) == PAIRING_PENDING) {
                    resetTo(HOME)
                    push(pairRoute(id))
                } else if (DeskLinkApplication.getInstance().getDevice(id)?.isPaired == true) {
                    select(id)
                    resetTo(HOME)
                    // The transfer notification opens the Files tab; any other way in lands on Home.
                    nav.select(if (intent.getBooleanExtra(EXTRA_OPEN_FILES, false)) AppTab.FILES.also { landingTab = it } else AppTab.HOME)
                }
            }
        }
    }

    override fun onStop() {
        org.desklink.mobile.plugins.notes.NotesStore.flush(this)
        super.onStop()
    }

    override fun onTopResumedActivityChanged(top: Boolean) {
        super.onTopResumedActivityChanged(top)
        shown = top
    }

    override fun onResume() {
        super.onResume()
        // Before Android 10 only one window is resumed at a time.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) shown = true
        // Also after one of Android's own dialogs (battery), which stops nothing here: the ongoing notification counts again.
        BackgroundService.instance?.refreshNotification()
    }

    override fun onPause() {
        shown = false
        super.onPause()
    }

    override fun onStart() {
        super.onStart()
        org.desklink.mobile.helpers.CrashLoop.clear(this)
        BackgroundService.Start(applicationContext)
        // A question from the computer whose heads-up was missed opens now that the person is here.
        org.desklink.mobile.plugins.capture.PhoneCapture.openIfWaiting(this)
        org.desklink.mobile.plugins.audio.PhoneAudio.openIfWaiting(this)
        // A permission or access changed in Android's settings meanwhile: the computers' "Ask on device" rows follow.
        org.desklink.mobile.plugins.desksettings.Asks.reportAll()
    }

    override fun onDestroy() {
        super.onDestroy()
        PreferenceManager.getDefaultSharedPreferences(applicationContext).unregisterOnSharedPreferenceChangeListener(this)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putStringArrayList(STATE_STACK, ArrayList(stack))
        outState.putStringArrayList(STATE_TABS, ArrayList(nav.snapshot()))
        notesEditing.value?.let { outState.putString(STATE_NOTE, it) }
        notesSegment?.let { outState.putInt(STATE_NOTES_SEGMENT, it) }
        outState.putString(STATE_SELECTED_DEVICE, selectedId)
    }

    // ---- navigation ----------------------------------------------------------------------------------

    private fun push(route: String) {
        if (stack.lastOrNull() != route) stack.add(route)
    }

    private fun pop() {
        if (stack.size > 1) stack.removeAt(stack.lastIndex)
    }

    private fun resetTo(route: String) {
        stack.clear()
        stack.add(route)
    }

    /** The screens a pairing passes through: the first-run permissions step (a desk may start the pairing while it is open), scan and compare codes. */
    private fun isPairingRoute(route: String) = route == CHOOSE || route == SCAN || route == SHOW_CODE || route.startsWith(PAIR_PREFIX)

    /** A pairing completed: the scan and pair screens go, anything else stays (the checklist may already be up, whichever finished first). */
    private fun settleAfterPairing() {
        val next = PairingStack.settle(stack.toList(), HOME, ::isPairingRoute)
        stack.clear()
        stack.addAll(next)
    }

    private fun select(id: String?) {
        selectedId = id
        val another = id != null && id != selection.getString(STATE_SELECTED_DEVICE, null)
        selection.edit { putString(STATE_SELECTED_DEVICE, id) }
        if (another) org.desklink.mobile.plugins.notes.NotesStore.follow(this)
        // The widgets follow the computer picked here.
        DeskSurfaces.refresh(this)
    }

    fun showMessage(message: String) {
        lifecycleScope.launch { snackbar.showSnackbar(message) }
    }

    /** A message with an Undo: [undo] runs if it is tapped within the snackbar's time; it replaces any Undo still showing. */
    fun showUndo(message: String, undo: () -> Unit) {
        lifecycleScope.launch { snackbar.showUndo(message, getString(R.string.undo), undo) }
    }

    /** A message with one button that fixes what it says ("Retry", "Turn on"). */
    private fun showFix(message: String, label: String, fix: () -> Unit) {
        lifecycleScope.launch { snackbar.showUndo(message, label, fix) }
    }

    /**
     * Keeps the selection on a paired computer (the last one picked, else the first), switches to
     * a newly paired one, and opens the pairing screen when a computer asks to pair.
     */
    private fun reconcile(paired: List<Device>) {
        val ids = paired.map { it.deviceId }.toSet()
        // Kept on disk: a pairing that finished while this activity was gone (the camera or a desk's prompt in front, ColorOS
        // reclaiming it) is still new when it comes back, so the checklist is not lost.
        val previous = knownPaired ?: FirstRun.knownPaired(defaultPrefs)
        if (ids != previous) FirstRun.setKnownPaired(defaultPrefs, ids)
        knownPaired = ids
        val fresh = PairingStack.fresh(previous, ids)
        if (fresh.isNotEmpty()) {
            val id = fresh.first()
            select(id)
            qrFlow.succeeded(id) // a QR pairing that completed: leaving the scan screen must not take it back
            val pairedHere = stack.any(::isPairingRoute)
            if (pairedHere) settleAfterPairing()
            val name = paired.first { it.deviceId == id }.name
            // The connected screen, over Home, for a pairing the person just did (not for a quiet restore).
            if (pairedHere && stack.size == 1 && stack.first() == HOME) push(CONNECTED_PREFIX + Uri.encode(name))
            showFix(getString(R.string.pair_paired_with, name), getString(R.string.guide_see_what)) { push(GUIDE) }
            // "Stay connected", queued, not pushed: a desk's prompt, the pairing screens or the first-share question may be in front right now.
            if (needsStayConnected(this, name)) FirstRun.setChecklistPending(defaultPrefs, true)
        } else if (selectedId !in ids) {
            select(paired.firstOrNull { it.isReachable }?.deviceId ?: paired.firstOrNull()?.deviceId)
        }
        DeskLinkApplication.getInstance().devices.values
            .firstOrNull { it.pairStatus == PairState.RequestedByPeer && it.isReachable }
            // The one that scanned the code on screen is asked about there.
            ?.takeUnless { SHOW_CODE in stack && it.deviceId == org.desklink.mobile.QrShower.approving.value }
            ?.let { asking -> if (stack.none { it == pairRoute(asking.deviceId) }) push(pairRoute(asking.deviceId)) }
        offerStayConnected(paired)
    }

    /** "Stay connected" comes up once the screen is free: this activity in front and nothing but Home under it. */
    private fun offerStayConnected(paired: List<Device>) {
        val resumed = lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)
        if (PairingStack.offerChecklistNow(FirstRun.checklistPending(defaultPrefs), resumed, paired.isNotEmpty(), stack, HOME)) {
            FirstRun.setChecklistPending(defaultPrefs, false)
            val name = paired.firstOrNull { it.deviceId == selectedId }?.name ?: paired.first().name
            if (needsStayConnected(this, name)) push(PERMISSIONS)
        }
    }

    @Composable
    private fun Root() {
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val paired = HomeModel.pairedDevices()
        // Also from the refresh loop, which keeps running while an idle Home is not redrawn; here it follows an action's tick at once.
        LaunchedEffect(tick) { reconcile(paired) }
        val holder = rememberSaveableStateHolder()
        ForgetLeftRoutes(stack.last(), holder, setOf(ONBOARDING, GUIDE))
        // A paired person never sees the welcome, now or if they unpair later.
        LaunchedEffect(paired.isNotEmpty()) {
            if (paired.isNotEmpty()) FirstRun.markSeen(defaultPrefs).also { onboardingSeen = true }
        }
        val onTabs = stack.last() == HOME && paired.isNotEmpty()
        // Enabled only while it handles Back (an enabled callback turns the system's back animation off): a pushed screen goes by the
        // predictive handler below, the tabs' own stack here.
        // A tab someone landed on from outside is left with one Back at its root; choosing another tab ends that.
        LaunchedEffect(nav.selected) { if (nav.selected != landingTab) landingTab = null }
        BackHandler(enabled = stack.size == 1 && onTabs && (nav.canGoBack || landingTab != null)) {
            if (landingTab == nav.selected && nav.stack(nav.selected).isEmpty()) finish() else nav.back()
        }
        var backProgress by androidx.compose.runtime.remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
        androidx.activity.compose.PredictiveBackHandler(enabled = stack.size > 1) { events ->
            try {
                events.collect { backProgress = it.progress }
                backProgress = 0f
                onBack(stack.last())
            } catch (e: kotlin.coroutines.cancellation.CancellationException) {
                backProgress = 0f
                throw e
            }
        }
        // Edge to edge: sideways, the navigation bar (3-button) and a camera cutout sit at the left or right edge.
        Box(Modifier.fillMaxSize().background(tokens.bg).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout).only(WindowInsetsSides.Horizontal))) {
            val reducedMotion = org.desklink.mobile.ui.compose.LocalReducedMotion.current
            val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl
            AnimatedContent(
                modifier = Modifier.graphicsLayer {
                    // The screen shrinks a little and lifts under the finger of a back swipe (before it is released).
                    val p = if (reducedMotion) 0f else backProgress
                    scaleX = 1f - 0.08f * p; scaleY = scaleX; alpha = 1f - 0.2f * p
                },
                targetState = stack.last(),
                transitionSpec = {
                    // A route opened over the one before slides in from the side and the old one drifts back; going back reverses it.
                    val moves = org.desklink.mobile.ui.compose.shell.RouteMotion
                    moves.transform(moves.direction(stack, initialState, targetState), reducedMotion, rtl)
                },
                label = "screen",
            ) { route ->
                holder.SaveableStateProvider(route) { Screen(route, paired) }
            }
            org.desklink.mobile.ui.compose.update.UpdatePromptHost(updateUi.sheetModel, updateUi.sheetActions)
            IntroductionPrompt()
            RemovePrompt()
            legacyDialog?.let { LegacyDialogHost(it) { legacyDialog = null } }
            // A computer's ask waiting for the person: on top of every screen, with the notification's own Allow / Not now.
            androidx.compose.foundation.layout.Column(Modifier.align(Alignment.TopCenter).screenTopPadding()) {
                org.desklink.mobile.ui.compose.components.IncomingAsksBanner(
                    org.desklink.mobile.plugins.desksettings.Asks.waiting(),
                    onAllow = { startActivity(org.desklink.mobile.plugins.desksettings.Asks.allowIntent(this@MainActivity, it.deskId, it.feature.key)) },
                    onNotNow = { org.desklink.mobile.plugins.desksettings.Asks.notNow(this@MainActivity, it.deskId, it.feature.key) },
                )
                // A computer's fix request: the same Fix / Not now as its notification (a sensitive fix is confirmed here, never in the shade).
                org.desklink.mobile.ui.compose.components.IncomingFixBanner(
                    org.desklink.mobile.plugins.permissions.FixPrompts.waiting(),
                    onFix = { startActivity(org.desklink.mobile.plugins.permissions.FixPrompts.fixIntent(this@MainActivity, it.deskId, it.fix, it.feature, it.id, now = true, nonce = it.nonce)) },
                    onNotNow = { org.desklink.mobile.plugins.permissions.FixPrompts.notNow(this@MainActivity, it.deskId, it.feature, it.id, it.nonce) },
                )
            }
            // Above the tab bar when it is showing.
            // The design's inverse snackbar: its action is the opposite theme's accent (the app's accent is 1.7:1 on it).
            org.desklink.mobile.ui.compose.components.DeskSnackbarHost(
                snackbar,
                Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = if (onTabs && !isWide()) 16.dp + TabBarHeight else 16.dp),
            )
        }
    }

    /** Back from the pairing screen is Cancel: it answers the computer that asked. */
    private fun onBack(route: String) {
        if (route.startsWith(PAIR_PREFIX)) {
            val id = route.removePrefix(PAIR_PREFIX)
            val device = DeskLinkApplication.getInstance().getDevice(id)
            // Only a pairing still in progress is answered; never one just accepted or done,
            // which would unpair the computer the person has just paired. One this device asked for
            // waits for the computer after "They match", and can be called off until it answers.
            if (device?.pairStatus == PairState.Requested || device?.pairStatus == PairState.RequestedByPeer && id != accepted) {
                device.cancelPairing()
            }
        }
        // Settings without a computer keep their pages on the Settings tab's stack.
        if (route == SETTINGS && nav.up(AppTab.SETTINGS)) return
        pop()
    }

    /** "Pair with a computer": how to pair. Nothing is asked first; the scan screen asks for the camera itself. */
    private fun startPairing() = push(CHOOSE)

    /**
     * The first run's "Pair with a computer": the same screen, with the one permission pairing itself needs asked over it, once:
     * notifications on Android 13+, because a computer's pairing request arrives as one. The primer explains it first; a no is fine.
     */
    private fun startFirstPairing() {
        startPairing()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, arrayOf(Manifest.permission.POST_NOTIFICATIONS), auto = true) { asking ->
                ActivityCompat.requestPermissions(this, asking, RESULT_NOTIFICATIONS_ENABLED)
            }
        }
    }

    private fun markOnboardingSeen() {
        FirstRun.markSeen(defaultPrefs)
        onboardingSeen = true
    }

    /** The computer whose request was just accepted here, until the acceptance is out. */
    private var accepted: String? = null

    /** The last pairing failure per computer, for the pairing screen. */
    private val pairFailures = androidx.compose.runtime.mutableStateMapOf<String, String>()

    @Composable
    private fun Screen(route: String, paired: List<Device>) {
        // Before the first reconcile the selection may be stale: never flash Welcome for it.
        val device = paired.firstOrNull { it.deviceId == selectedId } ?: paired.firstOrNull()
        when {
            route == HOME -> when {
                device != null -> TabsRoute(device, paired)
                FirstRun.showOnboarding(onboardingSeen, paired.size) -> OnboardingRoute(
                    paired = false,
                    onPair = { markOnboardingSeen(); startFirstPairing() },
                    onSkip = ::markOnboardingSeen,
                )
                else -> WelcomeScreen(onPair = ::startPairing, onSettings = { push(SETTINGS) }, onGuide = { push(GUIDE) }, onShowCode = { push(SHOW_CODE) })
            }
            route == ONBOARDING -> OnboardingRoute(
                paired = device != null,
                onPair = { pop(); if (device == null) startPairing() },
                onSkip = ::pop,
            )
            route == PERMISSIONS -> StayConnectedRoute(device?.name ?: getString(R.string.settings_your_computer), onSeeWhatYouCanDo = { resetTo(HOME); push(GUIDE) }) { resetTo(HOME) }
            route == GUIDE -> GuideRoute(device, paired, ::pop)
            route == ACTIONS || route == ACTIONS_SEARCH -> if (device != null) AllActionsRoute(device, paired, searchFirst = route == ACTIONS_SEARCH) else LaunchedEffect(route) { pop() }
            route == CHOOSE -> org.desklink.mobile.ui.compose.screen.pairing.PairChooseScreen(
                onScan = { push(SCAN) },
                onType = { startActivity(Intent(this, org.desklink.mobile.ui.CustomDevicesActivity::class.java)) },
                onShowCode = { push(SHOW_CODE) },
                onBack = ::pop,
                // A computer whose address was just typed shows up here to pair with, not only on the scan screen.
                nearby = run { @Suppress("UNUSED_VARIABLE") val refresh = tick; nearbyComputers() },
                onPairNearby = ::pairNearby,
            )
            route.startsWith(CONNECTED_PREFIX) -> org.desklink.mobile.ui.compose.screen.pairing.PairSuccessScreen(
                Uri.decode(route.removePrefix(CONNECTED_PREFIX)),
                // Straight on to "Stay connected" when it waits, without Home in between.
                onHome = { resetTo(HOME); offerStayConnected(paired) },
                onAnother = { pop(); push(CHOOSE) },
            )
            route == SCAN -> ScanRoute()
            route == SHOW_CODE -> ShowCodeRoute()
            route == DEVICES -> OnGlow { YourDevicesRoute() }
            route.startsWith(PAIR_PREFIX) -> PairRoute(route.removePrefix(PAIR_PREFIX))
            route == SETTINGS -> OnGlow { SettingsContent(device) }
            route.startsWith(VIEWER_PREFIX) -> ViewerRoute(route.removePrefix(VIEWER_PREFIX))
            else -> LaunchedEffect(route) { pop() }
        }
    }

    /** A settings page opened over the tabs: it has no glow of its own, and there is no tab shell behind it to show through. */
    @Composable
    private fun OnGlow(page: @Composable () -> Unit) = Box(Modifier.fillMaxSize()) {
        org.desklink.mobile.ui.compose.Atmosphere()
        page()
    }

    // ---- get started guide ----------------------------------------------------------------------------------

    /** The guide: the Settings detail pane on a wide window (selected in the list), a pushed page on a phone. */
    private fun openGuide() {
        if (resources.configuration.screenWidthDp >= org.desklink.mobile.ui.compose.shell.WIDE_DP) {
            nav.setStack(AppTab.SETTINGS, listOf(org.desklink.mobile.ui.compose.screen.settings.GUIDE_ROUTE))
            settingsLinks++
            nav.select(AppTab.SETTINGS)
        } else {
            push(GUIDE)
        }
    }

    /** "Get started": the same state and actions as Home, so a card says and does what Home's button would. */
    @Composable
    private fun GuideRoute(device: Device?, paired: List<Device>, onBack: (() -> Unit)?) {
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val state = device?.let { HomeModel.build(this, it, paired, emptyList()) }
        val actions = androidx.compose.runtime.remember(device) {
            device?.let { d -> homeActions(d) { showMessage(getString(R.string.home_share_screen_body, d.name)) } }
        }
        val resumed = org.desklink.mobile.ui.compose.screen.settings.rememberResumeTick()
        val trouble = androidx.compose.runtime.remember(resumed, device?.name) {
            permissionRows(this, device?.name ?: getString(R.string.settings_your_computer), request = {}).filter { it.id == "battery" || it.id == "oem" }
        }
        org.desklink.mobile.ui.compose.screen.guide.GuideScreen(
            state = state,
            onBack = onBack,
            onAction = { guideAction(it, device, actions, paired.size) },
            onBlocked = { card, title, blocker -> if (device != null && card.blockedBy != null) explainBlocked(device, card.blockedBy, title, blocker) },
            trouble = trouble,
            tiles = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU,
        )
    }

    /** A guide card's button: every action goes where Home's button (or Settings' row) for it goes. */
    private fun guideAction(action: org.desklink.mobile.ui.compose.screen.guide.GuideAction, device: Device?, actions: HomeActions?, pairedCount: Int) {
        // A tab or a Settings page: the guide goes, so what it opened is on screen.
        fun onTab(open: (HomeActions) -> Unit) = actions?.let { resetTo(HOME); open(it) } ?: startPairing()
        when (action) {
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.PAIR -> if (device == null) startPairing() else push(CHOOSE)
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.SEND_FILE -> actions?.onSendFiles?.invoke() ?: startPairing()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.SEND_CLIPBOARD -> actions?.onSendClipboard?.invoke() ?: startPairing()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.DESK_SCREEN -> actions?.onDeskScreen?.invoke() ?: startPairing()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.SHARE_SCREEN -> actions?.onShareScreen?.invoke() ?: startPairing()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.RING -> actions?.onRing?.invoke() ?: startPairing()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.LOCK -> actions?.onLock?.invoke() ?: startPairing()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.NOTIFICATIONS -> onTab { it.onOpenSettings(SettingsPage.SHARING.at("notifications")) }
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.GLIDE -> onTab { it.onOpenSettings(SettingsPage.CONTROL.route) }
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.TERMINALS -> onTab { it.onTerminals() }
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.NOTES -> onTab { it.onNewNote() }
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.TILES -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) offerTiles()
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.RETRY -> {
                BackgroundService.ForceRefreshConnections(this)
                showMessage(getString(R.string.home_looking_for, device?.name ?: getString(R.string.settings_your_computer)))
            }
            org.desklink.mobile.ui.compose.screen.guide.GuideAction.WIFI -> runCatching { startActivity(Intent(android.provider.Settings.ACTION_WIFI_SETTINGS)) }
        }
    }

    // ---- home ----------------------------------------------------------------------------------------------

    @Composable
    private fun TabsRoute(device: Device, paired: List<Device>) {
        // Re-read the devices on every refresh tick: they are not observable state.
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val id = device.deviceId
        val bucketViews by BucketEngine.views.collectAsState()
        val attention by TerminalAttentionBadge.pending.collectAsState()
        val running = TransferProgress.visibleFor(id)?.takeIf { !it.finished }
        val bucket = bucketViews[id]?.summary?.takeIf { !it.paused }
        val (filesBusy, filesProgress) = filesBadge(bucket != null, bucket?.fraction, running != null, running?.percent?.let { it / 100f })
        val settingsNeeds = androidx.compose.runtime.remember(slowRound, id, device.name) { missingPermissionTitles(this, device.name) }
        val settingsWaiting = settingsNeeds.isNotEmpty()
        val badges = TabBadges(
            link = device.toUiModel().connection,
            filesProgress = filesProgress,
            filesBusy = filesBusy,
            terminalsAttention = id in attention,
            settingsAttention = settingsWaiting,
            settingsNeeds = settingsNeeds.joinToString(", "),
        )
        FirstShareDialog(device)
        // Seen: opening the tab clears its dot.
        LaunchedEffect(nav.selected, id) {
            if (nav.selected == AppTab.TERMINALS) {
                TerminalAttentionBadge.clear(id)
                // The widget's "finished" badge goes with the tab's dot: this is where the finished sessions are listed.
                org.desklink.mobile.ui.surfaces.DeskSurfaces.clearFinished(this@MainActivity, id)
            }
        }
        // Settings opens at its list: a sub-page is not kept while another tab is showing.
        androidx.compose.runtime.LaunchedEffect(nav.selected) { if (nav.selected != AppTab.SETTINGS) nav.reset(AppTab.SETTINGS) }
        TabsShell(nav, badges, onQuickAction = { quickAction(it, device) }, contentBehindBar = if (notesEditing.value == null) AppTab.entries.toSet() else AppTab.entries.toSet() - AppTab.NOTES, swipeEnabled = notesEditing.value == null || nav.selected != AppTab.NOTES) { tab ->
            when (tab) {
                AppTab.HOME -> HomeTab(device, paired)
                AppTab.FILES -> FilesContent(device)
                AppTab.NOTES -> NotesContent(device)
                AppTab.TERMINALS -> TerminalsTab(
                    deviceId = id,
                    deskName = device.name,
                    onOpenSession = { sessionId -> startActivity(TerminalActivity.intent(this, id).putExtra(TerminalActivity.EXTRA_TERMINAL_ID, sessionId)) },
                    onNewTerminal = { launcher, cwd -> startActivity(TerminalActivity.intent(this, id, newTerminal = true, launcher = launcher, cwd = cwd)) },
                    onMessage = ::showMessage,
                    supported = org.desklink.mobile.plugins.permissions.Compat.supported(org.desklink.mobile.plugins.permissions.PeerKind.PHONE, org.desklink.mobile.plugins.permissions.PeerKind.of(device.deviceType), org.desklink.mobile.plugins.permissions.Neutral.TERMINALS),
                )
                AppTab.SETTINGS -> SettingsContent(device)
            }
        }
    }

    /**
     * After pairing, once per computer: what DeskLink may share with it. Both start off; nothing is shared that the person did
     * not tick. (A computer paired before this question keeps what it had and is never asked.)
     */
    @Composable
    private fun FirstShareDialog(device: Device) {
        val id = device.deviceId
        val needed by androidx.compose.runtime.produceState(false, id) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) { device.isPaired && org.desklink.mobile.helpers.FirstShare.needed(this@MainActivity, id) }
        }
        var gone by androidx.compose.runtime.remember(id) { mutableStateOf(false) }
        if (!needed || gone) return
        fun finish(clipboard: Boolean, notifications: Boolean, apply: Boolean) {
            gone = true
            CoroutineScope(Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("background")).launch { org.desklink.mobile.helpers.FirstShare.markDone(this@MainActivity, id) }
            if (apply && clipboard) setPluginEnabled(device, HomeModel.clipboardKey, true)
            if (apply && notifications) setPluginEnabled(device, Plugin.getPluginKey(NotificationsPlugin::class.java), true)
        }
        org.desklink.mobile.ui.compose.components.FirstShareDialog(
            device.name,
            onDone = { clipboard, notifications -> finish(clipboard, notifications, apply = true) },
            // Back or a tap outside is "ask me later": nothing is marked done, so it comes again the next time the app opens.
            onDismiss = { gone = true },
        )
    }

    /** A long-press on a tab. */
    private fun quickAction(action: QuickAction, device: Device) {
        when (action) {
            QuickAction.SWITCH_COMPUTER -> { nav.select(AppTab.HOME); computersRequest++ }
            QuickAction.SEND_FILES -> sendFiles(device)
            QuickAction.NEW_NOTE -> { nav.select(AppTab.NOTES); notesEditing.value = org.desklink.mobile.plugins.notes.NotesActivity.fresh() }
            QuickAction.NEW_TERMINAL -> if (!org.desklink.mobile.plugins.permissions.Compat.supported(org.desklink.mobile.plugins.permissions.PeerKind.PHONE, org.desklink.mobile.plugins.permissions.PeerKind.of(device.deviceType), org.desklink.mobile.plugins.permissions.Neutral.TERMINALS)) showMessage(getString(R.string.settings_not_available_on, device.name)) else startActivity(TerminalActivity.intent(this, device.deviceId, newTerminal = true))
        }
    }

    private fun sendFiles(device: Device) {
        device.loadedPlugins.values.flatMap { it.getUiButtons() }.firstOrNull { it.iconRes == R.drawable.share_plugin_action_24dp }
            ?.onClick?.invoke(this) ?: showMessage(getString(R.string.home_feature_off_for, device.name))
    }

    /** What Home and "All actions" both read: the state of the selected computer, and the "Finish setting up" rows behind it. */
    private class HomeInputs(val state: org.desklink.mobile.ui.compose.screen.home.HomeState, val setupRows: List<org.desklink.mobile.ui.compose.screen.settings.PermissionRow>, val asker: org.desklink.mobile.ui.compose.screen.settings.PermissionAsker)

    @Composable
    private fun rememberHomeInputs(device: Device, paired: List<Device>): HomeInputs {
        val stats = rememberConnectionStats(device.deviceId)
        val history = TransferHistory.revision
        // Off the main thread: the first read loads transfer_history.tsv, and every read waits on the publisher's appends.
        val records by androidx.compose.runtime.produceState(emptyList<org.desklink.mobile.plugins.share.TransferRecord>(), history, device.deviceId) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) { TransferHistory.store(this@MainActivity).forDevice(device.deviceId) }
        }
        val mirrored = androidx.compose.runtime.remember(slowRound, device.deviceId) { HomeModel.deskNotificationCount(this, device) }
        val resumed = rememberResumeTick()
        val asker = rememberPermissionAsker()
        val setupRows = androidx.compose.runtime.remember(resumed, asker.asked, device.name) { permissionRows(this, device.name, asker.ask, PermissionNeeds.remaining(this)) }
        featureRows = setupRows
        val missing = androidx.compose.runtime.remember(setupRows) { setupRows.filter { !it.granted && !it.unknown }.map { it.id }.toSet() }
        val state = HomeModel.build(this, device, paired, records).let { s ->
            (if (s.ready && stats != null) s.copy(path = stats.path.shown(), rttMs = stats.roundTripTimeMs?.toInt()) else s).copy(deskNotifications = mirrored)
        }.let { s -> s.copy(phone = s.phone.copy(missing = missing, canCall = org.desklink.mobile.plugins.telephony.TelephonyPlugin.canCall(this)), serviceKeepsStopping = androidx.compose.runtime.remember(tick, resumed, org.desklink.mobile.helpers.ServiceWatchdog.changes.intValue) { org.desklink.mobile.helpers.ServiceWatchdog.bannerDue(this) }) }
        return HomeInputs(state, setupRows, asker)
    }

    /** "All actions": the same state and actions as Home, so a row says and does what Home's would. */
    @Composable
    private fun AllActionsRoute(device: Device, paired: List<Device>, searchFirst: Boolean) {
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val inputs = rememberHomeInputs(device, paired)
        // The same sharing-info dialog Home opens for this row.
        var sharingInfo by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
        val actions = androidx.compose.runtime.remember(device) { homeActions(device) { sharingInfo = true } }
        org.desklink.mobile.ui.compose.screen.home.AllActionsScreen(inputs.state, actions, onBack = ::pop, searchFirst = searchFirst)
        if (sharingInfo) {
            DeskDialog(
                onDismissRequest = { sharingInfo = false },
                title = stringResource(R.string.home_share_screen_title, device.name),
                text = { Text(stringResource(R.string.home_share_screen_body, device.name)) },
                confirm = DialogAction(stringResource(R.string.ok)) { sharingInfo = false },
            )
        }
    }

    @Composable
    private fun HomeTab(device: Device, paired: List<Device>) {
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        var sharingInfo by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
        val actions = androidx.compose.runtime.remember(device, computersRequest) { homeActions(device) { sharingInfo = true } }
        val inputs = rememberHomeInputs(device, paired)
        val state = inputs.state
        val setupRows = inputs.setupRows
        val asker = inputs.asker
        val allowAll = rememberAllowAll(finishSetupRows(setupRows), asker)
        val finishSetup: (@Composable () -> Unit)? = if (!hasChecklistWork(setupRows)) null else {
            {
                // The card stays folded; a tap on it opens the steps as a sheet.
                var setupSheet by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
                FinishSetupCard(setupRows, false, { setupSheet = true }, allowAll)
                if (setupSheet) org.desklink.mobile.ui.compose.screen.onboarding.SetupStepsSheet(setupRows, onAllowAll = allowAll, onDismiss = { setupSheet = false })
            }
        }
        HomeScreen(state, actions, finishSetup)
        if (sharingInfo) {
            DeskDialog(
                onDismissRequest = { sharingInfo = false },
                title = stringResource(R.string.home_share_screen_title, device.name),
                text = { Text(stringResource(R.string.home_share_screen_body, device.name)) },
                confirm = DialogAction(stringResource(R.string.ok)) { sharingInfo = false },
            )
        }
    }

    @Composable
    private fun FilesContent(device: Device) {
        val revision = TransferHistory.revision
        val records by androidx.compose.runtime.produceState(emptyList<org.desklink.mobile.plugins.share.TransferRecord>(), revision, device.deviceId) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) { TransferHistory.store(this@MainActivity).forDevice(device.deviceId) }
        }
        @Suppress("UNUSED_VARIABLE") val refresh = tick // a speed that has gone quiet is taken away
        val shown = TransferProgress.visibleFor(device.deviceId)
        val running = shown?.takeIf { !it.finished }
        // A send that failed stays on the tab (with "Share again") until dismissed or the next transfer starts: the card's own 5 s are too short to act on.
        var failedCard by androidx.compose.runtime.saveable.rememberSaveable(device.deviceId, stateSaver = LiveTransfer.FailedSaver) { mutableStateOf<LiveTransfer?>(null) }
        // What ran when it failed, and which failure the card was for: a dismissed one stays away when the screen turns.
        var ranThen by androidx.compose.runtime.saveable.rememberSaveable(device.deviceId) { mutableStateOf(LongArray(0)) }
        var failedSeen by androidx.compose.runtime.saveable.rememberSaveable(device.deviceId) { mutableStateOf<Long?>(null) }
        val failedNow = TransferProgress.failedFor(device.deviceId)
        androidx.compose.runtime.LaunchedEffect(running?.jobId) {
            // The next transfer takes a failure away; one that was already running does not.
            if (running != null && running.jobId !in ranThen) failedCard = null
        }
        androidx.compose.runtime.LaunchedEffect(failedNow?.jobId) {
            if (failedNow != null && failedNow.jobId != failedSeen) {
                failedSeen = failedNow.jobId
                ranThen = TransferProgress.liveIds(device.deviceId)
                failedCard = LiveTransfer(
                    failedNow.title, failedNow.upload, null,
                    if (failedNow.upload) getString(R.string.files_live_failed) else getString(R.string.files_live_failed_download, device.name),
                    org.desklink.mobile.ui.compose.screen.transfers.LiveState.FAILED,
                )
            }
        }
        // Read off the main thread: a folder listing is disk I/O.
        // Only this computer's files; the folder name is read here too (checking a chosen folder is disk I/O).
        val unsaved by androidx.compose.runtime.produceState(emptyList<org.desklink.mobile.plugins.share.UnpublishedFiles.Item>(), revision, device.deviceId) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) {
                org.desklink.mobile.plugins.share.UnpublishedFiles.list(this@MainActivity).filter { it.deviceId == device.deviceId }
            }
        }
        val sendAgain by androidx.compose.runtime.produceState(emptyList<org.desklink.mobile.plugins.share.SendAgain.Item>(), revision, device.deviceId) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) {
                org.desklink.mobile.plugins.share.SendAgain.list(this@MainActivity).filter { it.deviceId == device.deviceId }
            }
        }
        val savedIn by androidx.compose.runtime.produceState(getString(R.string.files_saved_in_downloads), revision) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) { receivedFolderName() }
        }
        FilesTab(
            bucket = bucketUi,
            deviceId = device.deviceId,
            deskName = device.name,
            live = liveTransfer(running, device.name) ?: failedCard,
            onRetryLive = failedCard?.takeIf { it.upload }?.let { { failedCard = null; sendFiles(device) } },
            onDismissLive = { failedCard = null },
            alsoLive = TransferProgress.othersFor(device.deviceId).mapNotNull { row ->
                liveTransfer(row, device.name)?.let { it to { sendBroadcast(TransferProgress.cancelIntent(this, row)); showMessage(getString(R.string.transfers_cancelled)) } }
            } + listOfNotNull(failedCard?.takeIf { running != null }?.let { it to { failedCard = null } }),
            records = records,
            revision = revision,
            actions = androidx.compose.runtime.remember(device) { transferActions(device) },
            savedIn = savedIn,
            unsaved = unsaved,
            sendAgain = sendAgain,
            onSendAgain = { id ->
                lifecycleScope.launch(Dispatchers.IO) { org.desklink.mobile.plugins.share.SendAgain.dismiss(this@MainActivity, id) }
                sendFiles(device) // the picker
            },
            onDismissSendAgain = { id -> lifecycleScope.launch(Dispatchers.IO) { org.desklink.mobile.plugins.share.SendAgain.dismiss(this@MainActivity, id) } },
            retrying = retryingUnsaved,
            onRetryUnsaved = ::retryUnsaved,
            onDiscardUnsaved = { id -> lifecycleScope.launch(Dispatchers.IO) { org.desklink.mobile.plugins.share.UnpublishedFiles.discard(this@MainActivity, id) } },
        )
    }

    /** "the Downloads folder", or the folder chosen in Settings by its name; the Downloads folder when the chosen one is not there. */
    private fun receivedFolderName(): String {
        if (!ShareDestination.isCustomDestinationEnabled(this) || !ShareDestination.customFolderUsable(this)) return getString(R.string.files_saved_in_downloads)
        val chosen = PreferenceManager.getDefaultSharedPreferences(this).getString("share_destination_folder_uri", null)
        return chosen?.let { android.net.Uri.parse(it).lastPathSegment?.substringAfterLast(':')?.substringAfterLast('/') }?.takeIf { it.isNotBlank() }
            ?: getString(R.string.files_saved_in_downloads)
    }

    /** The files whose "Try again" is running: their card is disabled until it has an answer. */
    private val retryingUnsaved = androidx.compose.runtime.mutableStateListOf<String>()

    private fun retryUnsaved(id: String) {
        if (id in retryingUnsaved) return
        retryingUnsaved.add(id)
        lifecycleScope.launch(Dispatchers.IO) {
            val result = try {
                org.desklink.mobile.plugins.share.UnpublishedFiles.retry(this@MainActivity, id, org.desklink.mobile.plugins.share.DeviceStorageDestination(this@MainActivity))
            } finally {
                runOnUiThread { retryingUnsaved.remove(id) }
            }
            val text = when (result) {
                is org.desklink.mobile.plugins.share.UnpublishedFiles.Retry.Done ->
                    getString(R.string.files_unsaved_done, result.published.name) +
                        if (result.published.fellBackToDownloads) " " + getString(R.string.files_fell_back) else ""
                is org.desklink.mobile.plugins.share.UnpublishedFiles.Retry.Failed ->
                    result.freeUpBytes?.let { result.message + " " + getString(R.string.files_storage_free_up, org.desklink.mobile.helpers.Sizes.iec(it)) } ?: result.message
                else -> null
            }
            if (text != null) runOnUiThread { showMessage(text) }
        }
    }

    @Composable
    private fun NotesContent(device: Device) {
        // Re-read the devices on every refresh tick: they are not observable state (the clipboard switch reads a preference).
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        androidx.activity.compose.BackHandler(enabled = notesEditing.value != null && org.desklink.mobile.ui.compose.shell.LocalPageSettled.current) { notesEditing.value = null }
        NotesTab(
            notes = notesUi,
            host = this,
            deskName = device.name,
            clipboardOn = device.isPluginEnabled(HomeModel.clipboardKey),
            onClipboard = { on -> setPluginEnabled(device, HomeModel.clipboardKey, on) },
            onSendClipboard = { sendClipboard(device) },
            onMessage = ::showMessage,
            segmentRequest = notesSegment,
            onSegmentShown = { notesSegment = null },
        )
    }

    private fun sendClipboard(device: Device) {
        val clipboard = device.getPlugin(org.desklink.mobile.plugins.clipboard.ClipboardPlugin::class.java)
        when {
            clipboard == null -> showMessage(getString(R.string.home_feature_off_for, device.name))
            clipboard.deskIgnoresClipboard() -> showFix(getString(R.string.clipboard_desk_off, device.name), getString(R.string.home_turn_on)) {
                device.getPlugin(DeskSettingsPlugin::class.java)?.set(DeskSettingsPlugin.CLIPBOARD, true)
            }
            !clipboard.linkUp() -> showMessage(getString(R.string.home_cant_reach, device.name))
            clipboard.sendNow() -> showMessage(getString(R.string.home_clipboard_sent, device.name))
            org.desklink.mobile.plugins.clipboard.ClipboardListener.instance(this).lastRefusedTooLarge -> showMessage(getString(R.string.clipboard_too_large))
            else -> showMessage(getString(R.string.clipboard_nothing_sent))
        }
    }

    private fun homeActions(device: Device, onShareInfo: () -> Unit): HomeActions {
        val id = device.deviceId
        fun menu(name: Int) = device.loadedPlugins.values.flatMap { it.getUiMenuEntries() }.firstOrNull { it.name == getString(name) }
        fun run(entry: Plugin.PluginUiMenuEntry?, done: Int? = null) {
            if (entry == null) showMessage(getString(R.string.home_feature_off_for, device.name)) else {
                entry.onClick(this)
                done?.let { showMessage(getString(it, device.name)) }
            }
        }
        return HomeActions(
            onRemoveComputer = { removingId = it },
            onSelectComputer = ::select,
            onPairAnother = { push(CHOOSE) },
            onRetry = {
                BackgroundService.ForceRefreshConnections(this)
                if (device.isPaired && device.isReachable && !device.hasActiveWebRtcFeatureTransport) {
                    org.desklink.mobile.helpers.ThreadHelper.execute {
                        org.desklink.mobile.DeskLinkApplication.getInstance().webRtcCoordinator(device.deviceId)?.retryNow()
                    }
                }
                // Every pull asks again, but the line is said once in a while, not queued up behind itself.
                val now = SystemClock.elapsedRealtime()
                if (messageDue(now, lastLookingMessageAt, LOOKING_MESSAGE_EVERY_MS)) {
                    lastLookingMessageAt = now
                    showMessage(getString(R.string.home_looking_for, device.name))
                }
            },
            onEndLive = { SessionLiveNotification.endAll(this, id) },
            // Each goes to the desk's current player through the plugin of *now* (never one held
            // from before a reconnect), exactly one request per tap; tick shows the result at once.
            onPlayPause = { media(device) { it.togglePlayPause() } },
            onNext = { media(device) { it.next() } },
            onPrevious = { media(device) { it.previous() } },
            onSeek = { ms -> media(device) { it.seekTo(ms) } },
            onVolume = { level -> media(device) { it.setVolume(level) } },
            onSelectPlayer = { name -> media(device) { it.selectedPlayer = name } },
            onDeskScreen = {
                if (device.getPlugin(org.desklink.mobile.plugins.screen.ScreenControlPlugin::class.java) == null) showMessage(getString(R.string.home_feature_off_for, device.name))
                else startActivity(Intent(this, MousePadActivity::class.java).putExtra("deviceId", id))
            },
            // Extend as a direct action: remember Extend for this computer (as the viewer's own switch does), then open the same viewer.
            onExtendScreen = {
                if (device.getPlugin(org.desklink.mobile.plugins.screen.ScreenControlPlugin::class.java) == null) showMessage(getString(R.string.home_feature_off_for, device.name))
                else {
                    org.desklink.mobile.plugins.screen.ScreenDisplay.choose(this, id, org.desklink.mobile.plugins.screen.ScreenDisplay.EXTEND)
                    startActivity(Intent(this, MousePadActivity::class.java).putExtra("deviceId", id))
                }
            },
            onSendFiles = { sendFiles(device) },
            onSendLink = { url ->
                val share = device.getPlugin(SharePlugin::class.java)
                if (share == null) showMessage(getString(R.string.home_feature_off_for, device.name)) else {
                    share.share(Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_TEXT, url))
                    showMessage(getString(R.string.home_link_sent, device.name))
                }
            },
            onLock = { run(menu(R.string.lock_remote_device), null) }, // "Locked" is said when the desk reports it (LockDevicePlugin)
            onShareScreen = {
                when {
                    PhoneScreenCaptureService.sharingDeviceId == id -> PhoneScreenCaptureService.stopShare(this, id)
                    // Offered from here; the desk opens its Phone Screen window and asks back.
                    DeskLinkApplication.getInstance().offerPhoneScreen(id) -> showMessage(getString(R.string.home_share_offered, device.name))
                    else -> onShareInfo()
                }
            },
            onPing = { run(menu(R.string.send_ping), R.string.home_pinged) },
            onRing = { run(menu(R.string.ring), R.string.home_rang) },
            onOpenFiles = { nav.select(AppTab.FILES) },
            onUnlockDesk = {
                val unlock = device.getPlugin(org.desklink.mobile.plugins.deskunlock.DeskUnlockPlugin::class.java)
                when {
                    unlock == null -> showMessage(getString(R.string.home_feature_off_for, device.name))
                    unlock.ask() -> showMessage(getString(R.string.home_unlock_asking, device.name))
                    else -> showMessage(getString(R.string.settings_waiting_for, device.name))
                }
            },
            onSendClipboard = { sendClipboard(device) },
            onCancelTransfer = {
                if (TransferProgress.cancelShown(this, id)) showMessage(getString(R.string.transfers_cancelled))
            },
            onOpenRecent = { record -> transferActions(device).onOpen(record) },
            onTerminals = { nav.select(AppTab.TERMINALS) },
            onMessage = ::showMessage,
            onNewTerminal = { startActivity(TerminalActivity.intent(this, id, newTerminal = true)) },
            onOpenSettings = { route -> nav.reset(AppTab.SETTINGS); nav.push(AppTab.SETTINGS, route); settingsLinks++; nav.select(AppTab.SETTINGS) },
            onTurnOnNotifications = {
                org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, arrayOf(Manifest.permission.POST_NOTIFICATIONS)) { asking ->
                    ActivityCompat.requestPermissions(this, asking, RESULT_NOTIFICATIONS_ENABLED)
                }
            },
            onNotes = { nav.select(AppTab.NOTES) },
            onNote = { noteId -> nav.select(AppTab.NOTES); notesEditing.value = noteId },
            onNewNote = { nav.select(AppTab.NOTES); notesEditing.value = org.desklink.mobile.plugins.notes.NotesActivity.fresh() },
            onBucket = { nav.select(AppTab.FILES) },
            onUnavailable = ::showMessage,
            onBlocked = { action, title, blocker -> explainBlocked(device, action, title, blocker) },
            openComputersRequest = computersRequest,
            onComputersShown = { computersRequest = 0 },
            onGuide = { openGuide() },
            onAllActions = { push(ACTIONS) },
            onSearch = { push(ACTIONS_SEARCH) },
            onFixBackground = {
                org.desklink.mobile.helpers.OemBackground.open(this, android.os.Build.MANUFACTURER)
                // Being fixed: the stops already counted say nothing about it. The next one brings the card back.
                org.desklink.mobile.helpers.ServiceWatchdog.dismissBanner(this)
            },
            onDismissBackground = { org.desklink.mobile.helpers.ServiceWatchdog.dismissBanner(this) },
            onFeatureStep = { featureId, step -> featureStep(device, featureId, step) },
            onAddTiles = { if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) offerTiles() else showMessage(getString(R.string.guide_tiles_how)) },
        )
    }

    /** The permission rows Home's "Finish setting up" shows now, with their Allow: the steps of "Everything DeskLink does" run them. */
    private var featureRows: List<org.desklink.mobile.ui.compose.screen.settings.PermissionRow> = emptyList()

    /**
     * The one step of a row of "Everything DeskLink does": this phone's switch (and the permission it then needs), a permission row's
     * own Allow, the feature's own permission explanation, or Glide. Each does something on screen; Home opens the page after.
     */
    private fun featureStep(device: Device, featureId: String, step: org.desklink.mobile.ui.compose.screen.home.FeatureStep) {
        val feature = org.desklink.mobile.ui.compose.screen.home.Everything.features.firstOrNull { it.id == featureId } ?: return
        val key = (HomeModel.PLUGIN_FOR[feature.action ?: feature.id] ?: HomeModel.PLUGIN_FOR[feature.id])?.let { Plugin.getPluginKey(it) }
        fun allow(row: String) = featureRows.firstOrNull { it.id == row }?.allow?.invoke()
            ?: if (row == "accessibility") org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.open(this) else showMessage(getString(R.string.everything_step_permission))
        val glide = org.desklink.mobile.plugins.inputdevicesreceiver.Glide
        val receiver = { device.getPlugin(org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin::class.java) }
        when (step) {
            org.desklink.mobile.ui.compose.screen.home.FeatureStep.TurnOn -> {
                if (key == null) return showMessage(getString(R.string.home_feature_off_for, device.name))
                setPluginEnabled(device, key, true)
                showMessage(getString(R.string.everything_turned_on, getString(feature.name), device.name))
                // What it needs next is asked at once, so one tap gets it working.
                feature.needs?.takeIf { row -> featureRows.any { it.id == row && !it.granted && !it.unknown } }?.let(::allow)
            }
            is org.desklink.mobile.ui.compose.screen.home.FeatureStep.Permission -> allow(step.row)
            org.desklink.mobile.ui.compose.screen.home.FeatureStep.PluginPermission ->
                key?.let { device.pluginsWithoutPermissions[it] }?.let { showPluginPermission(it, optional = false) } ?: showMessage(getString(R.string.everything_step_permission))
            is org.desklink.mobile.ui.compose.screen.home.FeatureStep.Glide -> {
                glide.setAllowed(this, device.deviceId, true)
                receiver()?.reportAllowed()
                if (!org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(this)) org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.open(this)
                else showMessage(getString(R.string.everything_turned_on, getString(R.string.settings_glide_title), device.name))
            }
            org.desklink.mobile.ui.compose.screen.home.FeatureStep.GlideAgain -> {
                glide.clearNotices(device.deviceId)
                receiver()?.reportAllowed()
                showMessage(getString(R.string.everything_glide_again, device.name))
            }
        }
        tick++
    }

    /**
     * A dimmed action was tapped: one line saying why, and the fix: Retry or Turn on as the snackbar's button, a permission asked
     * at once (through the plugin's own explanation), or just where to turn it on at the computer. Nothing is sent to it.
     */
    private fun explainBlocked(device: Device, action: String, title: String, blocker: org.desklink.mobile.ui.compose.screen.home.Blocker) {
        // Never possible with this computer: nothing to ask it, and no problem to announce.
        if (blocker == org.desklink.mobile.ui.compose.screen.home.Blocker.CANT_EXTEND || blocker == org.desklink.mobile.ui.compose.screen.home.Blocker.CANT_UNLOCK) {
            return showMessage(getString(HomeDerive.message(blocker), title, device.name))
        }
        val health = if (HomeModel.PEER_FEATURES.containsKey(action)) HomeModel.health(device, action) else null
        val peerLine = health?.takeIf { it.side == org.desklink.mobile.plugins.permissions.Health.Side.PEER }
        val message = when {
            // The exact reason the other device reported, in the model's own words (docs/HEALTH.md).
            peerLine != null && (blocker == org.desklink.mobile.ui.compose.screen.home.Blocker.PEER_BLOCKED || blocker == org.desklink.mobile.ui.compose.screen.home.Blocker.ASK_FIX) ->
                peerLine.reason.words(device.name)
            else -> getString(HomeDerive.message(blocker), title, device.name)
        }
        // The problem is also a notification (once per feature and requirement), with Ask <computer> where only its person can fix it.
        if (health != null && peerLine != null && blocker != org.desklink.mobile.ui.compose.screen.home.Blocker.CANT_TELL) {
            HomeModel.PEER_FEATURES[action]?.key?.let { org.desklink.mobile.plugins.permissions.FixNotices.problem(this, device, it, health) }
        }
        val plugin = HomeModel.PLUGIN_FOR[action]?.let { Plugin.getPluginKey(it) }
        when (HomeDerive.fix(blocker)) {
            org.desklink.mobile.ui.compose.screen.home.Fix.RETRY -> showFix(message, getString(R.string.terminal_retry)) { BackgroundService.ForceRefreshConnections(this) }
            org.desklink.mobile.ui.compose.screen.home.Fix.TURN_ON_HERE ->
                if (plugin == null) showMessage(message) else showFix(message, getString(R.string.home_turn_on)) { setPluginEnabled(device, plugin, true) }
            org.desklink.mobile.ui.compose.screen.home.Fix.ALLOW -> {
                showMessage(message)
                device.pluginsWithoutPermissions[plugin]?.let { showPluginPermission(it, optional = false) }
            }
            org.desklink.mobile.ui.compose.screen.home.Fix.ASK_PEER -> {
                // The effective view says the other device's person has it off: ask through the same Asks machinery (a prompt there).
                val asker = device.getPlugin(DeskSettingsPlugin::class.java)
                val key = HomeModel.PEER_FEATURES[action]?.key
                if (key != null && asker?.askable(key) == true) {
                    showFix(message, getString(R.string.ask_peer_to_allow, device.name)) { asker.askDesk(key); tick++ }
                } else {
                    showMessage(message)
                }
            }
            org.desklink.mobile.ui.compose.screen.home.Fix.ASK_FIX -> {
                val asker = device.getPlugin(org.desklink.mobile.plugins.permissions.PermissionsPlugin::class.java)
                val feature = HomeModel.PEER_FEATURES[action]?.key
                if (health != null && asker?.fixAskable(health) == true) {
                    showFix(message, getString(org.desklink.mobile.R.string.health_ask_other, device.name)) { asker.askFix(feature, health); tick++ }
                } else {
                    showMessage(message)
                }
            }
            org.desklink.mobile.ui.compose.screen.home.Fix.ASK_COMPUTER -> {
                val asker = device.getPlugin(DeskSettingsPlugin::class.java)
                if (asker?.askable(ASK_UNLOCK) == true) {
                    showFix(message, getString(R.string.ask_on_computer)) { asker.askDesk(ASK_UNLOCK); tick++ }
                } else {
                    showMessage(message)
                }
            }
            org.desklink.mobile.ui.compose.screen.home.Fix.NONE -> showMessage(message)
        }
    }

    private fun media(device: Device, action: (org.desklink.mobile.plugins.mpris.MprisPlugin) -> Unit) {
        val plugin = device.getPlugin(org.desklink.mobile.plugins.mpris.MprisPlugin::class.java)
        if (plugin == null) showMessage(getString(R.string.home_feature_off_for, device.name)) else action(plugin)
        tick++
    }

    private fun requestMissing(permissions: List<String>) {
        val missing = permissions.filter { ContextCompat.checkSelfPermission(this, it) != PackageManager.PERMISSION_GRANTED }
        if (missing.isNotEmpty()) {
            org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, missing.toTypedArray()) { asking ->
                ActivityCompat.requestPermissions(this, asking, RESULT_CALL_PERMISSIONS)
            }
        }
    }

    /** Written at once, applied off the main thread: reloading plugins is blocking. */
    private fun setPluginEnabled(device: Device, key: String, on: Boolean) {
        CoroutineScope(Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("background")).launch {
            device.setPluginEnabled(key, on)
            // The desk's "Ask on device" rows follow this phone's state.
            runCatching { device.getPlugin(DeskSettingsPlugin::class.java)?.sendReport() }
        }
        tick++
    }

    // ---- pairing ---------------------------------------------------------------------------------------------

    /** Devices on this network that answered and are not paired yet: what can be paired with a tap. */
    private fun nearbyComputers() = DeskLinkApplication.getInstance().devices.values
        .filter { it.isReachable && !it.isPaired }
        .sortedBy { it.name.lowercase() }
        .map { NearbyComputer(it.deviceId, it.name, it.deviceType) }

    private fun pairNearby(id: String) {
        org.desklink.mobile.backends.lan.UnpairedLimits.shared.reserve(id)
        DeskLinkApplication.getInstance().getDevice(id)?.requestPairing()
        push(pairRoute(id))
    }

    @Composable
    private fun ScanRoute() {
        // Re-read the devices on every refresh tick: they are not observable state.
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val granted = ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
        var camera by androidx.compose.runtime.remember { mutableStateOf(granted) }
        val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
            camera = ok
            org.desklink.mobile.helpers.PermissionRecovery.onResult(this, ok)
            if (!ok) showMessage(getString(R.string.scan_camera_denied))
        }
        // Asked once per visit: a rotation or a restore re-runs the effect, and a second request while the first dialog is up came
        // back empty ("camera denied" under the open dialog).
        var askedCamera by rememberSaveable { mutableStateOf(false) }
        LaunchedEffect(Unit) {
            // Look again now, so computers on this network fill in while the camera starts.
            BackgroundService.ForceRefreshConnections(this@MainActivity)
            if (!granted && !askedCamera) {
                askedCamera = true
                // The primer first; "Not now" is remembered, and the screen's own Allow button asks again.
                org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this@MainActivity, arrayOf(Manifest.permission.CAMERA), auto = true) { request.launch(Manifest.permission.CAMERA) }
            }
        }
        val nearby = nearbyComputers()
        // Leaving the scan screen ends any pairing it started and the next visit scans afresh. A rotation is not leaving: the
        // flow lives in a ViewModel and the new composition picks the pairing up where it was.
        androidx.compose.runtime.DisposableEffect(Unit) {
            onDispose { if (!isChangingConfigurations) qrFlow.leave { id -> DeskLinkApplication.getInstance().getDevice(id)?.isPaired == true } }
        }
        val flowState = qrFlow.state
        val cameraBlocked = !(camera || granted) && org.desklink.mobile.helpers.PermissionRecovery.blocked(this, listOf(Manifest.permission.CAMERA)).isNotEmpty()
        // No camera yet and nobody to pair with on this network: one line of why, then the question (the scan screen needs the camera or a list).
        if (!(camera || granted) && nearby.isEmpty() && flowState is QrScanFlow.State.Scanning) org.desklink.mobile.ui.compose.screen.pairing.CameraPrimerScreen(
            onAllow = { org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, arrayOf(Manifest.permission.CAMERA)) { request.launch(Manifest.permission.CAMERA) } },
            onType = { startActivity(Intent(this, org.desklink.mobile.ui.CustomDevicesActivity::class.java)) },
            onBack = ::pop,
            blocked = cameraBlocked,
        ) else ScanScreen(
            nearby = nearby,
            camera = camera || granted,
            cameraBlocked = !(camera || granted) && org.desklink.mobile.helpers.PermissionRecovery.blocked(this, listOf(Manifest.permission.CAMERA)).isNotEmpty(),
            scanning = flowState is QrScanFlow.State.Scanning,
            stopped = flowState as? QrScanFlow.State.Stopped,
            attempt = qrFlow.round,
            onRescan = qrFlow::rescan,
            onAllowCamera = {
                        org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, arrayOf(Manifest.permission.CAMERA)) { request.launch(Manifest.permission.CAMERA) }
                    },
            onCode = ::onQrCode,
            onPairNearby = ::pairNearby,
            onClose = ::pop,
            onCameraError = { showMessage(getString(R.string.scan_camera_error)) },
            onTypeAddress = { startActivity(Intent(this, org.desklink.mobile.ui.CustomDevicesActivity::class.java)) },
            onShowCode = { pop(); push(SHOW_CODE) },
        )
        QrProgress()
        qrConflict?.let { (code, name) ->
            org.desklink.mobile.ui.compose.components.ReplacePairingDialog(
                name,
                onReplace = { qrConflict = null; startQrPairing(code, replaceExisting = true) },
                onCancel = { qrConflict = null; pop() },
            )
        }
    }

    // Held by a ViewModel: a rotation recreates the activity, but the pairing in progress must carry on.
    private val qrFlow by lazy { androidx.lifecycle.ViewModelProvider(this)[QrScanHolder::class.java].flow }

    /** A scanned code that would replace an existing pairing, waiting for the person's answer. */
    private var qrConflict: Pair<QrPairing.Code, String>?
        get() = prompts.qrConflict
        set(value) { prompts.qrConflict = value }

    /** The questions on screen, held by a ViewModel: a rotation must not close one. */
    private val prompts by lazy { androidx.lifecycle.ViewModelProvider(this)[MainPrompts::class.java] }

    private fun startQrPairing(code: QrPairing.Code, replaceExisting: Boolean) {
        // Decided here, before the worker that replaces a pairing drops it.
        val repairs = !replaceExisting && DeskLinkApplication.getInstance().getDevice(code.desktopId)?.isPaired == true
        if (!qrFlow.start(code.desktopId, repairs)) return
        val token = (qrFlow.state as QrScanFlow.State.Pairing).token
        // Every callback names its attempt: one that was cancelled or replaced can no longer move the screen.
        qrFlow.attach(
            token,
            QrPairing.pair(
                DeskLinkApplication.getInstance(),
                code,
                replaceExisting,
                onProgress = { stage -> runOnUiThread { qrFlow.progress(token, stage) } },
            ) { error ->
                // The worker has already taken back what it did.
                if (error != null) runOnUiThread { qrFlow.fail(token, error, undo = false) }
            },
        )
    }

    /** Connecting → verifying → paired, over the scan screen; paired goes to the desk's Home. Any failure ends it with a sentence. */
    @Composable
    private fun QrProgress() {
        val (id, stage, token, repairing) = qrFlow.state as? QrScanFlow.State.Pairing ?: return
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val device = DeskLinkApplication.getInstance().getDevice(id)
        // Scanned to repair a pairing this phone still has: done is being connected again, not "paired", which it already said.
        val paired = if (repairing) device?.hasActiveWebRtcFeatureTransport == true else device?.isPaired == true
        LaunchedEffect(paired) {
            if (paired) {
                qrFlow.succeeded(id) // from here nothing can undo it, whatever leaves the screen
                kotlinx.coroutines.delay(700)
                if (qrFlow.state is QrScanFlow.State.Pairing) {
                    qrFlow.reset()
                    select(id)
                    settleAfterPairing()
                }
            }
        }
        // The desk refused the proof (the code rotated), or the negotiation ended: say so at once, in words.
        // Keyed on the device itself: it may not exist yet while the phone is still connecting.
        androidx.compose.runtime.DisposableEffect(device) {
            val callback = object : org.desklink.mobile.PairingHandler.PairingCallback {
                override fun incomingPairRequest() = Unit
                override fun pairingSuccessful() = runOnUiThread { qrFlow.succeeded(id) }
                override fun pairingFailed(error: String) = runOnUiThread {
                    // A failure report about a computer that is paired is not this attempt failing: never take a pairing back for it.
                    if (repairing) qrFlow.fail(token, error, undo = false)
                    else if (DeskLinkApplication.getInstance().getDevice(id)?.isPaired != true) qrFlow.fail(token, error)
                }
                override fun unpaired(device: Device) = Unit
            }
            device?.addPairingCallback(callback)
            onDispose { device?.removePairingCallback(callback) }
        }
        // Nothing may spin for ever: whatever stage it hangs at, it ends here with a message.
        LaunchedEffect(token) {
            kotlinx.coroutines.delay(QrScanFlow.TIMEOUT_MS)
            if (!repairing && DeskLinkApplication.getInstance().getDevice(id)?.isPaired == true) return@LaunchedEffect
            val message = getString(
                if ((qrFlow.state as? QrScanFlow.State.Pairing)?.stage == QrPairing.Stage.VERIFYING) R.string.qr_progress_timeout else R.string.qr_error_not_reached,
            )
            qrFlow.fail(token, message, undo = !repairing)
        }
        val label = when {
            paired -> getString(R.string.qr_progress_paired, device?.name.orEmpty())
            stage == QrPairing.Stage.CONNECTING -> getString(R.string.qr_progress_connecting)
            else -> getString(R.string.qr_progress_verifying, device?.name.orEmpty())
        }
        // A way out whatever stage it hangs at. Scanning stays off until the person scans again.
        // Really cancels: the dial and the wait stop, a negotiation is ended, a pairing that completed meanwhile is undone.
        org.desklink.mobile.ui.compose.components.PairingProgressDialog(label, paired) {
            // Paired already (Cancel tapped as it completed, or during the "Paired" pause): that is not cancelled, it goes Home.
            if (!qrFlow.cancel { DeskLinkApplication.getInstance().getDevice(it)?.isPaired == true } && qrFlow.state is QrScanFlow.State.Pairing) {
                qrFlow.reset()
                select(id)
                settleAfterPairing()
            }
        }
    }

    /** QR pairing: one scan, nothing to compare (see QrPairing / pairing_qr.rs). */
    private fun onQrCode(text: String) {
        if (!qrFlow.accepts()) {
            android.util.Log.i("DeskLink/QrPairing", "Ignoring a code read while not scanning")
            return
        }
        val code = QrPairing.parse(text)
        // A code for one other device: refused at once, and it is not a wrong proof (nothing is sent).
        if (code?.scannerId != null && code.scannerId != org.desklink.mobile.helpers.DeviceHelper.getDeviceId(this)) {
            qrFlow.reject(getString(R.string.qr_error_other_scanner))
            return
        }
        if (code == null) {
            // The camera stays off until the person scans again, or the same wrong code would be read over and over.
            qrFlow.reject(getString(R.string.qr_not_a_pairing_code))
            return
        }
        // A code can name any desktop's public id, so replacing an existing pairing is the
        // person's decision, never the scan's.
        val conflict = QrPairing.conflictingPairing(DeskLinkApplication.getInstance(), code)
        if (conflict == null) startQrPairing(code, replaceExisting = false) else {
            qrFlow.reject(null)
            qrConflict = code to conflict.name
        }
    }

    /** This device SHOWS a pairing code (docs/ANY-TO-ANY.md 5.1); a scanner's valid proof is approved here with the existing consent. */
    @Composable
    private fun ShowCodeRoute() {
        var round by rememberSaveable { mutableIntStateOf(0) }
        // A rotation recomposes this route: it keeps the code on screen (and a pending approval), only "New code" or a first visit starts one.
        var startedRound by rememberSaveable { mutableIntStateOf(-1) }
        val resume = startedRound == round
        val code = androidx.compose.runtime.remember(round) {
            (if (resume) org.desklink.mobile.QrShower.resumable() else null) ?: org.desklink.mobile.QrShower.start(this)
        }
        LaunchedEffect(round) { startedRound = round }
        val matrix = androidx.compose.runtime.remember(code) { org.desklink.mobile.QrShower.matrix(org.desklink.mobile.QrShower.text(code)) }
        val asking by org.desklink.mobile.QrShower.approving.collectAsState()
        androidx.compose.runtime.DisposableEffect(Unit) { onDispose { if (!isChangingConfigurations) org.desklink.mobile.QrShower.cancel() } }
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val device = asking?.let { DeskLinkApplication.getInstance().getDevice(it) }
        LaunchedEffect(device?.pairStatus) {
            if (device?.isPaired == true) {
                org.desklink.mobile.QrShower.answered()
                select(device.deviceId)
                pop()
            } else if (device != null && device.pairStatus == PairState.NotPaired) org.desklink.mobile.QrShower.answered()
        }
        org.desklink.mobile.ui.compose.screen.pairing.ShowCodeScreen(
            code = matrix,
            deviceName = DeviceHelper.getDeviceName(this),
            onNewCode = { round++ },
            onClose = ::pop,
            asking = device?.takeIf { it.pairStatus == PairState.RequestedByPeer }?.name,
            onApprove = { device?.acceptPairing() },
            onRefuse = { device?.cancelPairing(); org.desklink.mobile.QrShower.answered() },
        )
    }

    /** "Your devices": every paired device with its state, latency, what it allows and, for two of them, the offer to connect. */
    @Composable
    private fun YourDevicesRoute() {
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val paired = HomeModel.pairedDevices()
        val rows = paired.map { d ->
            val rtt = androidx.compose.runtime.key(d.deviceId) { org.desklink.mobile.ui.compose.components.rememberConnectionStats(d.deviceId) }?.roundTripTimeMs?.toInt()
            val kind = org.desklink.mobile.plugins.permissions.PeerKind.of(d.deviceType)
            val negotiation = if (org.desklink.mobile.webrtc.WebRtcFeatureProfile.peer(d.deviceId) == null) org.desklink.mobile.plugins.permissions.Negotiation.CONNECTING else org.desklink.mobile.plugins.permissions.Negotiation.OK
            val (available, total, notHere) = org.desklink.mobile.ui.compose.screen.devices.YourDevices.summarise(kind, negotiation, org.desklink.mobile.plugins.permissions.PeerPermissions.get(d.deviceId))
            org.desklink.mobile.ui.compose.screen.devices.YourDevice(
                d.deviceId, d.name, kind, d.toUiModel().connection, rtt, available, total, notHere,
                introducible = d.hasActiveWebRtcFeatureTransport && org.desklink.mobile.webrtc.WebRtcFeatureProfile.peerAccepts(d.deviceId, org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol.PACKET_TYPE_INTRODUCE),
                type = d.deviceType,
                reinstalled = org.desklink.mobile.ReinstalledDesks.isMarked(d.deviceId),
            )
        }
        var offered by rememberSaveable { mutableStateOf<String?>(null) }

        org.desklink.mobile.ui.compose.screen.devices.YourDevicesScreen(
            rows,
            onBack = ::pop,
            offered = offered,
            onRemove = { removingId = it.id },
            onPairAnother = { push(CHOOSE) },
            onOffer = { p ->
                val app = DeskLinkApplication.getInstance()
                val a = app.getDevice(p.a.id); val b = app.getDevice(p.b.id)
                offered = if (a != null && b != null && org.desklink.mobile.plugins.introduce.Introductions.offer(a, b)) getString(R.string.your_devices_offer_sent, p.a.name, p.b.name) else getString(R.string.your_devices_offer_why)
            },
        )
    }

    /** The device whose "Remove" is being asked about (the device list, the computers sheet). */
    private var removingId: String?
        get() = prompts.removingId
        set(value) { prompts.removingId = value }

    /** "Remove <name>?" for [removingId], over every screen. */
    @Composable
    private fun RemovePrompt() {
        val id = removingId ?: return
        val d = DeskLinkApplication.getInstance().getDevice(id)
        if (d == null) {
            removingId = null
            return
        }
        org.desklink.mobile.ui.compose.screen.devices.RemoveDeviceDialog(d.name, away = !d.isReachable, onRemove = { removeDevice(d) }, onDismiss = { removingId = null })
    }

    /** "Remove": unpairs [d] (told now if it is connected, else when it next connects) and says so. */
    private fun removeDevice(d: org.desklink.mobile.Device) {
        val wasSelected = d.deviceId == selectedId
        d.unpair()
        if (wasSelected) select(null)
        tick++
        showMessage(getString(R.string.remove_device_done, d.name))
    }

    /** "Connect to <name>?": the oldest waiting introduction, Decline by default; a yes only lets the two pair when they meet. */
    @Composable
    private fun IntroductionPrompt() {
        val offers by org.desklink.mobile.plugins.introduce.Introductions.offers.collectAsState()
        LaunchedEffect(offers) {
            // Each offer vanishes by itself after 120 s: look again when the first one is due; the list then changes and the next timer starts.
            val wait = org.desklink.mobile.plugins.introduce.Introduce.nextExpiryInMs(offers, System.currentTimeMillis()) ?: return@LaunchedEffect
            kotlinx.coroutines.delay(wait)
            org.desklink.mobile.plugins.introduce.Introductions.refresh()
        }
        val offer = offers.firstOrNull() ?: return
        val who = DeskLinkApplication.getInstance().getDevice(offer.introducerId)?.name.orEmpty()
        org.desklink.mobile.ui.compose.screen.pairing.ConnectOfferDialog(
            name = offer.name,
            introducerName = who,
            onConnect = { org.desklink.mobile.plugins.introduce.Introductions.answer(offer, true) },
            onDecline = { org.desklink.mobile.plugins.introduce.Introductions.answer(offer, false) },
        )
    }

    @Composable
    private fun PairRoute(id: String) {
        // Re-read the devices on every refresh tick: they are not observable state.
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val device = DeskLinkApplication.getInstance().getDevice(id)
        // Pairing callbacks make the screen follow at once instead of on the next tick.
        androidx.compose.runtime.DisposableEffect(device) {
            val callback = object : org.desklink.mobile.PairingHandler.PairingCallback {
                override fun incomingPairRequest() = runOnUiThread { pairFailures.remove(id); accepted = null; tick++ }
                override fun codeReady() = runOnUiThread { tick++ }
                override fun pairingSuccessful() = runOnUiThread { tick++ }
                override fun pairingFailed(error: String) = runOnUiThread {
                    // Your own cancel is not a failure: no banner (the other side's cancel and real failures keep their words).
                    if (org.desklink.mobile.PairingHandler.isUserCancel(this@MainActivity, error)) pairFailures.remove(id) else pairFailures[id] = error
                    accepted = null; tick++
                }
                override fun unpaired(device: Device) = runOnUiThread { accepted = null; tick++ }
            }
            device?.addPairingCallback(callback)
            onDispose { device?.removePairingCallback(callback); accepted = null }
        }
        LaunchedEffect(device?.pairStatus) {
            device?.hidePairingNotification()
            if (device == null) pop()
            if (device?.isPaired == true) {
                accepted = null
                select(id)
                settleAfterPairing()
            }
        }
        device ?: return
        // Both people compare the code, whoever asked.
        val code = device.verificationKey
        val stage = when (device.pairStatus) {
            PairState.RequestedByPeer -> if (device.pairingHandler.answerable) PairStage.ASKED else PairStage.WAITING
            PairState.Requested -> if (code != null && !device.pairingHandler.confirmed) PairStage.ASKED else PairStage.WAITING
            else -> PairStage.IDLE
        }
        PairCodeScreen(
            PairCodeState(device.name, code, stage, message = pairFailures[id].takeIf { stage == PairStage.IDLE }),
            onCancel = { onBack(pairRoute(id)) },
            onMatch = {
                if (device.pairStatus == PairState.Requested) device.pairingHandler.confirmPairing() else {
                    accepted = id
                    device.acceptPairing()
                }
                tick++
            },
            onRequest = {
                pairFailures.remove(id)
                device.requestPairing()
            },
        )
    }

    // ---- transfers ---------------------------------------------------------------------------------------------

    private fun liveTransfer(running: TransferProgress.Transfer?, deskName: String = ""): LiveTransfer? {
        running ?: return null
        if (running.resuming) return LiveTransfer(running.title, running.upload, running.percent?.let { it / 100f }, getString(R.string.files_live_paused, deskName), org.desklink.mobile.ui.compose.screen.transfers.LiveState.PAUSED)
        val speed = TransferProgress.speed(running).takeIf { it > 0 }?.let { getString(R.string.transfers_speed, org.desklink.mobile.helpers.Sizes.iec(it)) }
        if (running.saving) return LiveTransfer(running.title, running.upload, null, getString(R.string.files_saving_label))
        // The lane in its words ("fast, over Wi-Fi", "over the secure link", "through the internet (slower)"), as Home and the notification say it.
        val lane = org.desklink.mobile.plugins.share.TransferNotification.laneWord(this, running.deviceId, running.upload, running.title)
        return LiveTransfer(running.title, running.upload, running.percent?.let { it / 100f }, listOfNotNull(speed, lane).joinToString(" · ").ifEmpty { getString(if (running.upload) R.string.home_transfer_sending else R.string.home_transfer_receiving) })
    }

    /** Read when used, so one object serves for as long as the computer does. */
    private fun transferActions(device: Device) = TransferActions(
        onBack = {},
        onSendFiles = { sendFiles(device) },
        onCancelLive = {
            if (TransferProgress.cancelShown(this, device.deviceId)) showMessage(getString(R.string.transfers_cancelled))
        },
        onOpen = { record ->
            when (previewKind(record.mime, record.name)) {
                PreviewKind.IMAGE, PreviewKind.VIDEO -> push(VIEWER_PREFIX + record.id)
                else -> openWith(record)
            }
        },
        onShare = { record ->
            handOver {
                val share = Intent(Intent.ACTION_SEND).setType(record.mime ?: "*/*")
                    .putExtra(Intent.EXTRA_STREAM, shareableUri(record))
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                Intent.createChooser(share, record.name)
            }
        },
        onOpenWith = ::openWith,
        onRemove = { record -> TransferHistory.remove(this, record.id) },
    )

    /** Another app opens it, read access granted through our FileProvider for local files. */
    private fun openWith(record: TransferRecord) = handOver {
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(shareableUri(record), record.mime ?: "*/*")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        Intent.createChooser(view, record.name)
    }

    /** Share / Open with: a file DeskLink may no longer read is said, never a crash. */
    private fun handOver(intent: () -> Intent) {
        when (OpenElsewhere.start(this, intent)) {
            OpenElsewhere.Outcome.STARTED -> Unit
            OpenElsewhere.Outcome.NO_APP -> showMessage(getString(R.string.transfers_no_app))
            OpenElsewhere.Outcome.NOT_ALLOWED -> showMessage(getString(R.string.transfers_not_allowed))
        }
    }

    private fun shareableUri(record: TransferRecord): android.net.Uri {
        val uri = android.net.Uri.parse(record.uri)
        return if (uri.scheme == "file") {
            androidx.core.content.FileProvider.getUriForFile(this, "$packageName.fileprovider", java.io.File(uri.path.orEmpty()))
        } else {
            uri
        }
    }

    @Composable
    private fun ViewerRoute(id: String) {
        val loaded by androidx.compose.runtime.produceState<List<org.desklink.mobile.plugins.share.TransferRecord>?>(null, TransferHistory.revision) {
            value = kotlinx.coroutines.withContext(Dispatchers.IO) { TransferHistory.store(this@MainActivity).all() }
        }
        val all = loaded ?: return // not read yet: nothing to show, and not a missing record
        val record = all.firstOrNull { it.id == id }
        if (record == null) {
            LaunchedEffect(id) { pop() }
            return
        }
        when (previewKind(record.mime, record.name)) {
            PreviewKind.VIDEO -> VideoViewer(record, onBack = ::pop)
            else -> ImageViewer(
                all.filter { it.deviceId == record.deviceId && previewKind(it.mime, it.name) == PreviewKind.IMAGE },
                id,
                onBack = ::pop,
            )
        }
    }

    // ---- settings ---------------------------------------------------------------------------------------------

    @Composable
    private fun SettingsContent(device: Device?) {
        // Re-read the devices on every refresh tick: they are not observable state.
        @Suppress("UNUSED_VARIABLE") val refresh = tick
        val desk = device?.let {
            DeskSettings(
                id = it.deviceId,
                name = it.name,
                clipboardOn = it.isPluginEnabled(HomeModel.clipboardKey),
                notificationsOn = it.isPluginEnabled(Plugin.getPluginKey(NotificationsPlugin::class.java)),
                key = SslHelper.getCertificateHash(it.certificate).filter(Char::isLetterOrDigit).uppercase().take(8).chunked(2).joinToString(":"),
                // The desk-only switches are a desk's alone: a phone's report has the generic parts only.
                remote = it.getPlugin(DeskSettingsPlugin::class.java)?.settings?.takeIf { s -> s.fromDesk },
                peerReport = org.desklink.mobile.plugins.permissions.PeerPermissions.get(it.deviceId),
                kind = org.desklink.mobile.plugins.permissions.PeerKind.of(it.deviceType),
                peerVersion = it.deviceInfo.appVersion,
                lacks = it.lacks,
                phoneMediaOn = it.isPluginEnabled(Plugin.getPluginKey(MprisReceiverPlugin::class.java)),
                pending = it.getPlugin(DeskSettingsPlugin::class.java)?.pending.orEmpty(),
                callsOn = it.isPluginEnabled(Plugin.getPluginKey(org.desklink.mobile.plugins.telephony.TelephonyPlugin::class.java)),
                showCaller = org.desklink.mobile.plugins.telephony.TelephonyPlugin.showCaller(this, it.deviceId),
                glideOn = org.desklink.mobile.plugins.inputdevicesreceiver.Glide.allowed(this, it.deviceId),
                deskSoundOn = org.desklink.mobile.plugins.audio.PhoneAudio.playDeskSound(this, it.deviceId),
                deskMayPlay = org.desklink.mobile.plugins.audio.PhoneAudio.deskMayPlay(this, it.deviceId),
                micConsent = org.desklink.mobile.plugins.audio.PhoneAudio.consented(this, it.deviceId),
                contactsOn = it.isPluginEnabled(Plugin.getPluginKey(org.desklink.mobile.plugins.contacts.ContactsPlugin::class.java)),
                contactsReadable = ContextCompat.checkSelfPermission(this, Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED,
                accessibilityOn = org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(this),
                deskNotificationsOn = it.isPluginEnabled(Plugin.getPluginKey(org.desklink.mobile.plugins.receivenotifications.ReceiveNotificationsPlugin::class.java)),
                activityOn = it.isPluginEnabled(Plugin.getPluginKey(org.desklink.mobile.plugins.activity.ActivityPlugin::class.java)),
                ready = it.hasActiveWebRtcFeatureTransport,
                asker = it.getPlugin(DeskSettingsPlugin::class.java),
            )
        }
        fun deskSet(key: String, on: Boolean) = device?.getPlugin(DeskSettingsPlugin::class.java)?.set(key, on)
        SettingsTab(
            desk = desk,
            onGuide = { openGuide() },
            guide = { back -> GuideRoute(device, HomeModel.pairedDevices(), back) },
            route = nav.top(AppTab.SETTINGS),
            onOpen = { nav.push(AppTab.SETTINGS, it) },
            // Beside the list a page is chosen, not pushed: the stack is that page (a subpage under its group).
            onSelect = { route -> nav.setStack(AppTab.SETTINGS, listOf(route)) },
            onSplit = { nav.split = it },
            onBack = { nav.up(AppTab.SETTINGS) },
            waitingPermissions = waitingPermissions(this, device?.name ?: getString(R.string.settings_your_computer)),
            about = { AboutRoute { nav.up(AppTab.SETTINGS) } },
            updates = { org.desklink.mobile.ui.compose.update.UpdatesSettings(updateUi.settingsModel(), updateUi.settingsActions) },
            updatesConfigured = updateUi.settingsModel().configured,
            linkCount = settingsLinks,
            onSwitchComputer = { nav.select(AppTab.HOME); computersRequest++ },
            actions = SettingsActions(
                // One writer per setting: these are this phone's plugins, the desk's own
                // switches go through onDeskSetting only.
                onPhoneClipboard = { on -> device?.let { setPluginEnabled(it, HomeModel.clipboardKey, on) } },
                onPhoneNotifications = { on -> device?.let { setPluginEnabled(it, Plugin.getPluginKey(NotificationsPlugin::class.java), on) } },
                onActivity = { on ->
                    device?.let { setPluginEnabled(it, Plugin.getPluginKey(org.desklink.mobile.plugins.activity.ActivityPlugin::class.java), on) }
                    // Notification access is asked for only now, when the person turns this on.
                    if (on && !org.desklink.mobile.plugins.notifications.NotificationReceiver.hasReadNotificationsPermission(this)) {
                        org.desklink.mobile.helpers.NotificationAccessRoute.open(this)
                    }
                },
                onDeskSetting = { key, on -> deskSet(key, on) },
                onPhoneMedia = { on ->
                    device?.let { setPluginEnabled(it, Plugin.getPluginKey(MprisReceiverPlugin::class.java), on) }
                    // Notification access is asked for only now, when the person turns this on.
                    if (on && !org.desklink.mobile.plugins.notifications.NotificationReceiver.hasReadNotificationsPermission(this)) {
                        org.desklink.mobile.helpers.NotificationAccessRoute.open(this)
                    }
                },
                onCalls = { on ->
                    device?.let { setPluginEnabled(it, Plugin.getPluginKey(org.desklink.mobile.plugins.telephony.TelephonyPlugin::class.java), on) }
                    // Asked only now, when the person turns calls on; the rows under Permissions stay until granted.
                    if (on) requestMissing(buildList {
                        add(Manifest.permission.READ_PHONE_STATE)
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) add(Manifest.permission.ANSWER_PHONE_CALLS)
                        add(Manifest.permission.CALL_PHONE)
                    })
                },
                onShowCaller = { on ->
                    device?.let { d ->
                        org.desklink.mobile.plugins.telephony.TelephonyPlugin.setShowCaller(this, d.deviceId, on)
                        // Who calls is read from the dialer's notification; names from contacts are optional.
                        if (on && !org.desklink.mobile.plugins.notifications.NotificationReceiver.hasReadNotificationsPermission(this)) {
                            org.desklink.mobile.helpers.NotificationAccessRoute.open(this)
                        } else if (on) requestMissing(listOf(Manifest.permission.READ_CONTACTS))
                        d.launchBackgroundReloadPluginsFromSettings()
                    }
                    tick++
                },
                onDeskNotifications = { on ->
                    device?.let { setPluginEnabled(it, Plugin.getPluginKey(org.desklink.mobile.plugins.receivenotifications.ReceiveNotificationsPlugin::class.java), on) }
                    if (on && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) requestMissing(listOf(Manifest.permission.POST_NOTIFICATIONS))
                },
                onDeskSound = { on -> device?.let { setDeskSound(it.deviceId, on) } },
                onMicConsent = { on ->
                    device?.let { d ->
                        if (!on) org.desklink.mobile.plugins.audio.PhoneAudio.forgetConsent(this, d.deviceId)
                        tick++
                    }
                },
                onDeskMayPlay = { on ->
                    device?.let {
                        org.desklink.mobile.plugins.audio.PhoneAudio.setDeskMayPlay(this, it.deviceId, on)
                        // Turned off while it plays: it stops now.
                        if (!on && org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom == it.deviceId && !org.desklink.mobile.plugins.audio.PhoneAudio.playDeskSound(this, it.deviceId)) {
                            DeskLinkApplication.getInstance().webRtcCoordinator(it.deviceId)?.stopDeskSound()
                        }
                    }
                    tick++
                },
                onContacts = { on -> device?.let { setContactsShared(it, on) } },
                onGlide = { on ->
                    device?.let { d ->
                        org.desklink.mobile.plugins.inputdevicesreceiver.Glide.setAllowed(this, d.deviceId, on)
                        d.getPlugin(org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin::class.java)?.reportAllowed()
                        // Turned off mid-glide: the desk gets its pointer back now.
                        if (!on) d.getPlugin(org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin::class.java)
                            ?.takeIf { org.desklink.mobile.plugins.inputdevicesreceiver.Glide.activeDesk == d.deviceId }?.stop(release = true)
                    }
                    tick++
                },
                onPairAnother = { push(CHOOSE) },
                onShowCode = { push(SHOW_CODE) },
                onYourDevices = { push(DEVICES) },
                onSendClipboard = { device?.let(::sendClipboard) },
                onChooseNotificationApps = { device?.getPlugin(NotificationsPlugin::class.java)?.openAppFilter(this) },
                onAddTiles = { if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) offerTiles() },
                onOpenBucket = { nav.select(AppTab.FILES); if (stack.last() != HOME) resetTo(HOME) },
                onUnpair = {
                    device?.unpair()
                    select(null)
                    resetTo(HOME)
                    nav.reset(AppTab.SETTINGS)
                    nav.select(AppTab.HOME)
                },
                onEncryptionInfo = { device?.let(::showEncryptionInfo) },
                onRecreate = ::recreate,
                onMessage = ::showMessage,
            ),
        )
    }

    /**
     * F5: "Share contacts with <desk>". Turning it on says what is shared first, then Android asks for
     * the permission; turning it off makes the plugin tell the desk to delete its copy.
     */
    private fun setContactsShared(device: Device, on: Boolean) {
        val key = Plugin.getPluginKey(org.desklink.mobile.plugins.contacts.ContactsPlugin::class.java)
        if (!on) return setPluginEnabled(device, key, false)
        legacyDialog = LegacyDialog.Contacts(device.name, device.deviceId)
    }

    private fun shareContacts(deviceId: String) {
        val device = DeskLinkApplication.getInstance().getDevice(deviceId) ?: return
        setPluginEnabled(device, Plugin.getPluginKey(org.desklink.mobile.plugins.contacts.ContactsPlugin::class.java), true)
        requestMissing(listOf(Manifest.permission.READ_CONTACTS))
    }

    /** F1: "Play <desk>'s sound here" — remembered, and asked for (or stopped) on the live link now. */
    private fun setDeskSound(deviceId: String, on: Boolean) {
        org.desklink.mobile.ui.compose.screen.sound.playDesk(this, deviceId, org.desklink.mobile.helpers.DeskNames.of(deviceId), on)
        tick++
    }

    private fun showEncryptionInfo(device: Device) {
        legacyDialog = LegacyDialog.Encryption(SslHelper.getCertificateHash(SslHelper.certificate), SslHelper.getCertificateHash(device.certificate), "${device.protocolVersion}")
    }

    private var legacyDialog: LegacyDialog?
        get() = prompts.dialog
        set(value) { prompts.dialog = value }

    @Composable
    private fun LegacyDialogHost(dialog: LegacyDialog, close: () -> Unit) {
        when (dialog) {
            is LegacyDialog.Contacts -> org.desklink.mobile.ui.compose.components.ShareContactsDialog(dialog.desk, onShare = { close(); shareContacts(dialog.deviceId) }, onCancel = close)
            is LegacyDialog.Encryption -> org.desklink.mobile.ui.compose.screen.settings.EncryptionInfoDialog(dialog.mine, dialog.theirs, dialog.version, close)
            LegacyDialog.Tiles -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                val tiles = tileChoices()
                org.desklink.mobile.ui.compose.components.TilePickerDialog(tiles.map { getString(it.second) }, onPick = { close(); addTile(tiles[it]) }, onCancel = close)
            }
        }
    }

    private fun tileChoices() = listOf(
        Triple(org.desklink.mobile.ui.surfaces.LockDeskTileService::class.java, R.string.tile_lock_desk, R.drawable.sym_lock),
        Triple(org.desklink.mobile.ui.surfaces.KeepAwakeTileService::class.java, R.string.tile_keep_awake, R.drawable.sym_coffee),
        Triple(org.desklink.mobile.ui.surfaces.RingDeskTileService::class.java, R.string.tile_ring_desk, R.drawable.sym_vibration),
        Triple(org.desklink.mobile.plugins.clipboard.ClipboardTileService::class.java, R.string.send_clipboard, R.drawable.sym_content_paste),
    )

    @androidx.annotation.RequiresApi(Build.VERSION_CODES.TIRAMISU)
    private fun addTile(tile: Triple<Class<out android.service.quicksettings.TileService>, Int, Int>) {
        val (cls, label, icon) = tile
        getSystemService(android.app.StatusBarManager::class.java)?.requestAddTileService(
            android.content.ComponentName(this, cls),
            getString(label),
            android.graphics.drawable.Icon.createWithResource(this, icon),
            mainExecutor,
        ) { result ->
            if (result == android.app.StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED) showMessage(getString(R.string.surfaces_tile_added))
        }
    }

    /** Picks one of DeskLink's Quick Settings tiles and asks the system to add it (API 33+). */
    private fun offerTiles() {
        legacyDialog = LegacyDialog.Tiles
    }

    @Composable
    private fun AboutRoute(onBack: () -> Unit) {
        val about = androidx.compose.runtime.remember { getApplicationAboutData(this) }
        // No ground of its own: the shell's page and glow show through, as on every other page (and no second status-bar gap inside the glass pane).
        val inPane = org.desklink.mobile.ui.compose.screen.settings.LocalSettingsPane.current
        Column(Modifier.fillMaxSize().then(if (inPane) Modifier else Modifier.screenTopPadding())) {
            ScreenHeader(onBack)
            Box(Modifier.weight(1f)) {
                AboutScreen(
                    aboutData = about,
                    onOpenUrl = { url -> org.desklink.mobile.helpers.SystemSettingsOpener.openInBrowser(this@MainActivity, url) },
                    onCopyDetails = {
                        getSystemService(android.content.ClipboardManager::class.java)
                            ?.setPrimaryClip(android.content.ClipData.newPlainText(getString(R.string.about_copy_details), aboutReportDetails(about)))
                        showMessage(getString(R.string.about_copied))
                    },
                    onEasterEggTriggered = { startActivity(Intent(this@MainActivity, EasterEggActivity::class.java)) },
                    onLicensesClicked = { startActivity(Intent(this@MainActivity, LicensesActivity::class.java)) },
                    onReplayTour = { push(ONBOARDING) },
                )
            }
        }
    }

    // ---- results -------------------------------------------------------------------------------------------------

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        when {
            requestCode == RESULT_NEEDS_RELOAD -> CoroutineScope(Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("background")).launch {
                org.desklink.mobile.helpers.PluginAccess.reloadGranted()
            }
            requestCode == STORAGE_LOCATION_CONFIGURED && resultCode == RESULT_OK && data != null ->
                ShareDestination.saveStorageLocationPreference(this, data.data)
            else -> @Suppress("DEPRECATION") super.onActivityResult(requestCode, resultCode, data)
        }
    }

    private fun isPermissionGranted(permissions: Array<String>, grantResults: IntArray, permission: String): Boolean {
        val index = ArrayUtils.indexOf(permissions, permission)
        return index != ArrayUtils.INDEX_NOT_FOUND && grantResults[index] == PackageManager.PERMISSION_GRANTED
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        org.desklink.mobile.helpers.PermissionRecovery.onResult(this, ArrayUtils.contains(grantResults, PackageManager.PERMISSION_GRANTED))
        // Granted or refused, what the computers read as this phone's blockers may have changed (docs/HEALTH.md).
        org.desklink.mobile.plugins.permissions.PermissionsReporter.reportAll()
        if (!ArrayUtils.contains(grantResults, PackageManager.PERMISSION_GRANTED)) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && isPermissionGranted(permissions, grantResults, Manifest.permission.WRITE_EXTERNAL_STORAGE)) {
            // Android 10+ needs a writable folder chosen by hand for received files.
            @Suppress("DEPRECATION")
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), STORAGE_LOCATION_CONFIGURED)
        }
        // A new permission: reload the plugins that waited for it.
        CoroutineScope(Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("background")).launch {
            org.desklink.mobile.helpers.PluginAccess.reloadGranted()
        }
    }

    override fun onSharedPreferenceChanged(sharedPreferences: SharedPreferences, key: String?) {
        if (DeviceHelper.KEY_DEVICE_NAME_PREFERENCE == key) {
            BackgroundService.ForceRefreshConnections(this) // Re-send our identity packet
        }
    }

    companion object {
        /**
         * The window the person uses now, with the banners of what a computer asks: their notifications need not pop up over them.
         * Not merely on the screen: on a tablet in desktop mode another app's window can cover this one, which stays resumed.
         */
        @Volatile
        var shown = false
            internal set

        /** The system's "tile preferences" intent for the clipboard tile (a long-press on it). */
        @JvmStatic
        fun isClipboardTileLongPress(intent: Intent): Boolean {
            if (intent.action != "android.service.quicksettings.action.QS_TILE_PREFERENCES") return false
            // Typed: any app can send this action, with anything under the key.
            val tile = runCatching { intent.getParcelableCompat<android.content.ComponentName>(Intent.EXTRA_COMPONENT_NAME) }.getOrNull()
            return tile?.className == org.desklink.mobile.plugins.clipboard.ClipboardTileService::class.java.name
        }
        /** Launcher shortcuts (res/xml/shortcuts.xml). */
        const val ACTION_NEW_NOTE = "org.desklink.mobile.action.NEW_NOTE"
        const val ACTION_ADD_TO_BUCKET = "org.desklink.mobile.action.ADD_TO_BUCKET"
        /** asks.json toDesk: unlocking with this phone. */
        private const val ASK_UNLOCK = "unlockNearby"
        /** Debug builds: opens the welcome flow without touching stored data (see [handleIntent]). */
        const val EXTRA_DEBUG_WELCOME = "desklink.debug.welcome"
        const val EXTRA_DEVICE_ID = "deviceId"
        const val EXTRA_OPEN_FILES = "openFiles"
        const val EXTRA_OPEN_TERMINALS = "openTerminals"
        const val EXTRA_OPEN_NOTES = "openNotes"
        const val EXTRA_SNIPPETS = "snippets"
        private const val NOTES_SEGMENT_SNIPPETS = 1

        /** Opens the app on the Notes tab (on Snippets when asked): where the note editor goes when there is nothing to edit. */
        fun notesIntent(context: Context, snippets: Boolean = false): Intent =
            Intent(context, MainActivity::class.java)
                .putExtra(EXTRA_OPEN_NOTES, true).putExtra(EXTRA_SNIPPETS, snippets)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        /**
         * The snackbar text of the next [terminalsIntent]: process-local, never an extra, because MainActivity is exported and
         * any app could otherwise put its own words in our snackbar.
         */
        @Volatile private var terminalsMessage: String? = null
        internal fun takeTerminalsMessage(): String? = terminalsMessage.also { terminalsMessage = null }

        /** Opens the app on [deviceId]'s Terminals tab, with [message] in its snackbar. The one way anything "opens the terminals". */
        fun terminalsIntent(context: Context, deviceId: String?, message: String? = null): Intent {
            // Widgets make this intent on every redraw, with nothing to say: that must not take a message not read yet.
            if (message != null) terminalsMessage = message
            return Intent(context, MainActivity::class.java)
                .putExtra(EXTRA_OPEN_TERMINALS, true)
                .apply {
                    deviceId?.takeIf { it.isNotEmpty() }?.let { putExtra(EXTRA_DEVICE_ID, it) }
                }
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        const val EXTRA_NOTE_ID = "noteId"
        const val PAIR_REQUEST_STATUS = "pair_req_status"
        const val PAIRING_PENDING = "pending"
        const val RESULT_NEEDS_RELOAD = RESULT_FIRST_USER
        const val RESULT_NOTIFICATIONS_ENABLED = RESULT_FIRST_USER + 1
        const val RESULT_CALL_PERMISSIONS = RESULT_FIRST_USER + 2
        const val FLAG_FORCE_OVERVIEW = "forceOverview"
        const val EXTRA_SETTINGS_PAGE = "settingsPage"

        private const val LOOKING_MESSAGE_EVERY_MS = 5_000L

        /** Whether a line said at [last] may be said again at [now]. */
        fun messageDue(now: Long, last: Long, every: Long): Boolean = now - last >= every
        private const val HOME = "home"
        private const val SCAN = "scan"
        private const val CHOOSE = "pair_choose"
        private const val CONNECTED_PREFIX = "connected/"
        private const val SHOW_CODE = "show-code"
        private const val DEVICES = "devices"
        private const val SETTINGS = "settings"
        private const val ONBOARDING = "onboarding"
        private const val PERMISSIONS = "permissions"
        private const val GUIDE = "guide"
        private const val ACTIONS = "actions"
        /** "All actions" opened from Home's search button: the keyboard is already up. */
        private const val ACTIONS_SEARCH = "actions-search"
        private const val VIEWER_PREFIX = "viewer/"
        private const val PAIR_PREFIX = "pair/"
        private fun pairRoute(id: String) = PAIR_PREFIX + id

        /** True until this process's first MainActivity is created: only then is the splash held. */
        @Volatile private var coldStart = true
    }
}

/** The dialog on top of the screens now (consent, fingerprints, tile picker): one at a time. */
internal sealed interface LegacyDialog {
    class Contacts(val desk: String, val deviceId: String) : LegacyDialog
    class Encryption(val mine: String, val theirs: String, val version: String) : LegacyDialog
    object Tiles : LegacyDialog
}

/** What [MainActivity] is asking the person, kept over a rotation. */
internal class MainPrompts : androidx.lifecycle.ViewModel() {
    var qrConflict by mutableStateOf<Pair<QrPairing.Code, String>?>(null)
    var removingId by mutableStateOf<String?>(null)
    var dialog by mutableStateOf<LegacyDialog?>(null)
}
