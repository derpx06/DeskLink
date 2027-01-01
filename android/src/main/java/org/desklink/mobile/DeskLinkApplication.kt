/*
 * SPDX-FileCopyrightText: 2023 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile

import android.app.Application
import android.os.Build
import android.os.Handler
import android.os.StrictMode
import android.os.StrictMode.ThreadPolicy
import android.os.StrictMode.VmPolicy
import android.util.Log
import androidx.annotation.WorkerThread
import org.desklink.mobile.backends.BaseLink
import org.desklink.mobile.backends.BaseLinkProvider.ConnectionReceiver
import org.desklink.mobile.backends.lan.LanLink
import org.desklink.mobile.backends.relay.RelayLink
import org.desklink.mobile.backends.relay.RelayLinkProvider
import org.desklink.mobile.helpers.CrashReporter
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.LifecycleHelper
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.helpers.security.RsaHelper
import org.desklink.mobile.helpers.security.SslHelper
import org.desklink.mobile.helpers.ThreadHelper
import org.desklink.mobile.helpers.TrustedDevices
import org.desklink.mobile.PairingHandler.PairingCallback
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.DisconnectReason
import org.desklink.mobile.transport.LegacyLanTransport
import org.desklink.mobile.ui.ThemeUtil
import org.desklink.mobile.webrtc.WebRtcSessionCoordinator
import org.desklink.mobile.webrtc.WebRtcScreenDirection
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.desklink.mobile.BuildConfig
import org.slf4j.impl.HandroidLoggerAdapter
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.Date
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicReference


/*
 * This class holds all the active devices and makes them accessible from every other class.
 * It also takes care of initializing all classes that need so when the app boots.
 * It provides a ConnectionReceiver that the BackgroundService uses to ping this class every time a new DeviceLink is created.
 */
class DeskLinkApplication : Application() {
    fun interface DeviceListChangedCallback {
        fun onDeviceListChanged()
    }

    val devices: ConcurrentHashMap<String, Device> = ConcurrentHashMap()

    /** The single owner of live LAN session identity and transport generations. */
    val sessionManager = DeviceManager()

    private val legacyLanBindings = ConcurrentHashMap<BaseLink, SessionBinding>()
    private val webRtcCoordinators = ConcurrentHashMap<String, WebRtcSessionCoordinator>()

    /** Each desktop's session password, in memory only. Outlives its coordinator, which is
     * replaced on every reconnect; dropped on unpair, never persisted. */
    private val sessionPasswords = ConcurrentHashMap<String, AtomicReference<String?>>()

    /** Whether the person was viewing this desktop when its WebRTC peer went away, so the view
     * is asked for again once a rebuilt peer is ready. Outlives the coordinator, like the password. */
    private val screenResumes = ConcurrentHashMap<String, java.util.concurrent.atomic.AtomicBoolean>()

    /**
     * The bootstrap link to this device is known-healthy right now, so make sure
     * a WebRTC session exists.
     *
     * Called on every heartbeat, which is the point. WebRTC previously started
     * only on a *reconnect* — so a link that came up once and then stayed up
     * had exactly one chance, and if that attempt was lost the session sat in
     * "Connecting" forever with every WebRTC-gated feature dead. Waiting for the
     * desktop's `restart_request` was no better: it is one packet, unacked, and
     * observed not to arrive.
     *
     * `onBootstrapReconnected` is idempotent — it returns immediately when a
     * feature transport is already live — so calling it repeatedly costs a map
     * lookup and a boolean, and turns the heartbeat into a self-healing tick
     * rather than only a liveness probe.
     */
    fun onBootstrapHealthy(deviceId: String) {
        webRtcCoordinators[deviceId]?.onBootstrapReconnected()
    }

    /** The local interface moved: every live WebRTC peer's candidates are stale. */
    fun onLocalNetworkMoved() {
        webRtcCoordinators.values.forEach(WebRtcSessionCoordinator::onLocalNetworkMoved)
    }

    /** The default network changed: peers bootstrapped away from home rebuild once (docs/RELAY.md §6). */
    fun onDefaultNetworkMoved() {
        devices.values.filter { !it.hasLanLink }.forEach { device ->
            webRtcCoordinators[device.deviceId]?.onLocalNetworkMoved()
        }
    }

    private val deviceListChangedCallbacks = ConcurrentHashMap<String, DeviceListChangedCallback>()

    /** Debug: how long after the process started [onCreate] finished (the main thread's share of a cold start). */
    @Volatile var startupProcessAgeMs = 0L
        private set

    override fun onCreate() {
        super.onCreate()
        _instance = this
        CrashReporter.install(this)
        // A service the gate left on when the process died is switched off once idle.
        runCatching { org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.onAppStart(this) }
        // The crash-loop times are read here, off the main thread, so the service's safe-mode check answers from memory.
        org.desklink.mobile.helpers.CrashLoop.preload(this)
        org.desklink.mobile.helpers.AppLog.init(this)
        // The Notes widget hides its titles when the screen goes off and shows them after unlock.
        org.desklink.mobile.ui.surfaces.widgets.DeskWidgets.watchLock(this)
        // Hidden, no settings row; inert while OFF_LAN_PAIRING_COMPILED is false (see PairingTransport).
        org.desklink.mobile.backends.PairingTransport.requested = runCatching {
            android.preference.PreferenceManager.getDefaultSharedPreferences(this)
                .getBoolean(org.desklink.mobile.backends.PairingTransport.OFF_LAN_PREFERENCE, false)
        }.getOrDefault(false)
        org.desklink.mobile.helpers.AppLog.event("app", "started ${BuildConfig.VERSION_NAME}")
        // "Stopped, tap to restart": a feature that threw is reloaded from its settings.
        org.desklink.mobile.helpers.Guarded.restart = {
            kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("restart")).launch {
                devices.values.forEach(Device::reloadPluginsFromSettings)
            }
        }
        setupSL4JLogging()
        Log.d("DeskLink/Application", "onCreate")
        ThemeUtil.setUserPreferredTheme(this)
        DeviceHelper.initializeDeviceId(this)
        step("Rsa keys") { RsaHelper.initialiseRsaKeys(this) }
        step("TLS certificate") { SslHelper.initialiseCertificate(this) }
        // Preference files the first screens read; their paths are looked up here, before StrictMode is armed, so the
        // main thread finds them cached (the lookup checks the disk once per file and Context).
        listOf("stored_menu_selection", org.desklink.mobile.helpers.PerPeerState.LABELS).forEach { getSharedPreferences(it, MODE_PRIVATE) }
        step("Plugin table") { PluginFactory.initPluginInfo(this) }
        step("Notification channels") { NotificationHelper.initializeChannels(this) }
        // Lists the crash folder (disk): off the main thread, after the channels it posts to exist.
        ThreadHelper.execute { CrashReporter.offerPendingReport(this) }
        LifecycleHelper.initializeObserver()
        org.desklink.mobile.plugins.clipboard.ClipboardListener.followForeground(this)
        // Objects holding Compose state are made here, on the main thread before any composition,
        // so a background thread touching them first cannot create state a running composition
        // cannot read (see PluginFactory.instantiatePluginForDevice).
        org.desklink.mobile.plugins.audio.PhoneAudio.hearingFrom
        org.desklink.mobile.plugins.capture.PhoneCapture.current
        org.desklink.mobile.plugins.screen.ScreenDisplay.viewArea
        org.desklink.mobile.plugins.screen.ScreenControlPlugin.latestStatus
        org.desklink.mobile.plugins.screen.PhoneScreenCaptureService.sharingDeviceId
        org.desklink.mobile.plugins.share.TransferProgress.current
        // Before any plugin can load: an upgraded phone keeps its clipboard and notification sharing from the very first session
        // (a background thread could lose the race with plugin loading and leave them off for one run).
        step("Privacy defaults") { runCatching { org.desklink.mobile.helpers.PrivacyDefaults.grandfather(this) } }
        step("Remembered devices") { loadRememberedDevicesFromSettings() }
        // Snippets and notes (F6): opened and pruned off the main thread, before a screen asks.
        org.desklink.mobile.plugins.notes.NotesStore.preload(this)
        // The Bucket's state: read once off the main thread.
        org.desklink.mobile.helpers.ThreadHelper.execute {
            org.desklink.mobile.plugins.folders.BucketEngine.start(this)
        }
        // Gallery: the folder watchers of the computers that accept images, registered once per process.
        org.desklink.mobile.plugins.gallery.GalleryWatcher.kick(this)
        // 0.3 removed several features: what they stored is deleted once, off the main thread.
        org.desklink.mobile.helpers.ThreadHelper.execute {
            org.desklink.mobile.helpers.RemovedFeatures.runOnce(this)
            runCatching { org.desklink.mobile.plugins.findmyphone.RingVolume.restoreIfLeft(this) }
            runCatching { org.desklink.mobile.plugins.battery.DndSync.Restore.resumeAfterRestart(this) }
        }
        // Housekeeping nobody waits for: one thread, in order, a few seconds after the first screens (deferred, not dropped).
        Handler(mainLooper).postDelayed({ org.desklink.mobile.helpers.ThreadHelper.execute(::housekeeping) }, HOUSEKEEPING_DELAY_MS)

        if (BuildConfig.DEBUG && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            StrictMode.setVmPolicy(
                VmPolicy.Builder(StrictMode.getVmPolicy())
                    .detectActivityLeaks()
                    .detectLeakedClosableObjects()
                    .detectLeakedRegistrationObjects()
                    .detectFileUriExposure()
                    .detectContentUriWithoutPermission()
                    .detectCredentialProtectedWhileLocked()
                    .detectIncorrectContextUse()
                    .detectUnsafeIntentLaunch()
                    //.detectBlockedBackgroundActivityLaunch()
                    .penaltyLog()
                    .build()
            )
        }
        if (BuildConfig.DEBUG) {
            // Everything that touches the disk or the network on the main thread is logged (tag StrictMode), from
            // here on: the start-up above is the one place that reads preferences before anything is shown.
            StrictMode.setThreadPolicy(ThreadPolicy.Builder().detectAll().penaltyLog().build())
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                startupProcessAgeMs = android.os.SystemClock.elapsedRealtime() - android.os.Process.getStartElapsedRealtime()
                Log.i("DeskLink/Startup", "Application.onCreate done $startupProcessAgeMs ms after the process started")
            }
        }
    }

    /** Another language, dark mode or text size: the widgets and tiles are drawn anew too. */
    override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
        super.onConfigurationChanged(newConfig)
        org.desklink.mobile.ui.surfaces.DeskSurfaces.refresh(this)
    }

    /** What start-up used to run in parallel at once, now one after the other on a worker; each step fails alone. */
    private fun housekeeping() {
        // The transfer history keeps 30 days: pruned once per start.
        runCatching { org.desklink.mobile.plugins.share.TransferHistory.store(this).prune() }
        runCatching { org.desklink.mobile.plugins.share.TransferNotification.sweep(this) }
        // Received files that could not be saved are kept a week; leftovers of a crash a day. Not only when a transfer starts.
        runCatching { org.desklink.mobile.plugins.share.UnpublishedFiles.prune(this) }
        // Long-press the app icon: "New note" and "Add to Bucket" (added beside the share shortcuts). A binder call to the launcher.
        runCatching {
            listOf(
                Triple("new_note", R.string.shortcut_new_note, R.drawable.shortcut_new_note) to org.desklink.mobile.ui.MainActivity.ACTION_NEW_NOTE,
                Triple("add_to_bucket", R.string.shortcut_add_to_bucket, R.drawable.shortcut_bucket) to org.desklink.mobile.ui.MainActivity.ACTION_ADD_TO_BUCKET,
            ).forEach { (info, action) ->
                val (id, label, icon) = info
                androidx.core.content.pm.ShortcutManagerCompat.pushDynamicShortcut(
                    this,
                    androidx.core.content.pm.ShortcutInfoCompat.Builder(this, id)
                        .setShortLabel(getString(label))
                        .setIcon(androidx.core.graphics.drawable.IconCompat.createWithResource(this, icon))
                        .setIntent(android.content.Intent(action).setClass(this, org.desklink.mobile.ui.MainActivity::class.java))
                        .build(),
                )
            }
        }
    }

    /** Debug: what each main-thread step of start-up costs, to find what to move off it (tag DeskLink/Startup). */
    private inline fun step(name: String, block: () -> Unit) {
        if (!BuildConfig.DEBUG) return block()
        val from = android.os.SystemClock.elapsedRealtime()
        block()
        Log.i("DeskLink/Startup", "$name ${android.os.SystemClock.elapsedRealtime() - from} ms")
    }

    private fun setupSL4JLogging() {
        HandroidLoggerAdapter.DEBUG = BuildConfig.DEBUG
        HandroidLoggerAdapter.ANDROID_API_LEVEL = Build.VERSION.SDK_INT
        HandroidLoggerAdapter.APP_NAME = getString(R.string.product_name)
    }

    override fun onTerminate() {
        Log.d("DeskLink/Application", "onTerminate")
        webRtcCoordinators.values.forEach(WebRtcSessionCoordinator::close)
        devices.values.forEach(Device::closeLifecycle)
        sessionManager.terminateAll()
        super.onTerminate()
    }

    fun addDeviceListChangedCallback(key: String, callback: DeviceListChangedCallback) {
        deviceListChangedCallbacks[key] = callback
    }

    fun removeDeviceListChangedCallback(key: String) {
        deviceListChangedCallbacks.remove(key)
    }

    private fun onDeviceListChanged() {
        Log.i("MainActivity", "Device list changed, notifying ${deviceListChangedCallbacks.size} observers.")
        deviceListChangedCallbacks.values.forEach(DeviceListChangedCallback::onDeviceListChanged)
        org.desklink.mobile.ui.surfaces.DeskSurfaces.refresh(this)
    }

    fun getDevice(id: String?): Device? {
        if (id == null) {
            return null
        }
        return devices[id]
    }

    fun <T : Plugin> getDevicePlugin(deviceId: String?, pluginClass: Class<T>): T? {
        val device = getDevice(deviceId)
        return device?.getPlugin(pluginClass)
    }

    fun startWebRtcScreenCapture(deviceId: String?, permissionData: android.content.Intent): Boolean {
        val device = getDevice(deviceId) ?: return false
        return runCatching {
            webRtcCoordinatorFor(device).startPhoneScreenCapture(permissionData)
        }.isSuccess
    }

    /** Allow tapped on a desk's ask: the desk waits again while Android's sheet is up (F25). */
    fun keepPhoneScreenAskAlive(deviceId: String?) {
        getDevice(deviceId)?.let { device -> runCatching { webRtcCoordinatorFor(device).keepPhoneScreenAskAlive() } }
    }

    /** Whether that desk still waits for this phone's screen. */
    fun deskAwaitsPhoneScreen(deviceId: String?): Boolean {
        // A query: never creates a coordinator (8 executors and disk I/O on the main thread) for a device without one.
        return runCatching { webRtcCoordinator(deviceId)?.awaitsPhoneScreen() == true }.getOrDefault(false)
    }

    fun stopWebRtcScreenCapture(deviceId: String?) {
        getDevice(deviceId)?.let { webRtcCoordinatorFor(it).stopPhoneScreenCapture() }
    }

    /** MediaProjection failure is recoverable for the paired WebRTC session;
     * it stops only the requested screen view. */
    fun reportWebRtcScreenCaptureFailure(deviceId: String?, reason: String) {
        getDevice(deviceId)?.let { webRtcCoordinatorFor(it).onPhoneScreenCaptureFailure(reason) }
    }

    /** Remote view/control entry points used only by explicit UI actions. */
    fun requestRemoteView(deviceId: String?, direction: WebRtcScreenDirection): Boolean {
        val device = getDevice(deviceId) ?: return false
        return runCatching {
            webRtcCoordinatorFor(device).requestRemoteView(direction)
            true
        }.onFailure { error ->
            Log.w("DeskLink/RemoteSession", "Could not request remote view", error)
        }.getOrDefault(false)
    }

    /** Home → Share screen: offer this phone's screen to the desk (`offer-view`). */
    fun offerPhoneScreen(deviceId: String?): Boolean {
        val device = getDevice(deviceId) ?: return false
        return runCatching {
            webRtcCoordinatorFor(device).offerPhoneScreen()
            true
        }.onFailure { error ->
            Log.w("DeskLink/RemoteSession", "Could not offer the phone screen", error)
        }.getOrDefault(false)
    }

    fun requestRemoteControl(deviceId: String?, explicit: Boolean = false): Boolean {
        val device = getDevice(deviceId) ?: return false
        return runCatching {
            webRtcCoordinatorFor(device).requestRemoteControl(explicit)
            true
        }.onFailure { error ->
            Log.w("DeskLink/RemoteSession", "Could not request remote control", error)
        }.getOrDefault(false)
    }

    /** The desktop's session password, as the person typed it; offered with the next screen request. */
    fun setSessionPassword(deviceId: String?, password: String) {
        getDevice(deviceId)?.let { webRtcCoordinatorFor(it).sessionPassword.set(password) }
    }

    /** SCREEN_ON: every live peer is probed at once and rebuilt if silent (contract B2). */
    fun onScreenOn() = webRtcCoordinators.values.forEach { runCatching { it.onScreenOn() } }
    fun onScreenOff() {
        // A pointer on a dark screen helps no one, and the desk would wait for it: it goes back.
        runCatching { org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.endActive(release = true) }
        webRtcCoordinators.values.forEach { runCatching { it.onScreenOff() } }
        BackgroundService.instance?.recheckPowerLease()
    }

    /** The live WebRTC connection's identity for [deviceId], or null (see [org.desklink.mobile.ui.SessionGate]). */
    fun connectionKey(deviceId: String?): Long? = webRtcCoordinator(deviceId)?.connectionKey()

    /** The session password known for [deviceId] this run, if any. */
    fun sessionPassword(deviceId: String?): String? = deviceId?.let { sessionPasswords[it]?.get() }

    /** The terminal client of a paired device; it outlives any activity, so rotation keeps sessions. */
    /**
     * The terminal client of a paired device. Application-owned and never creating a coordinator:
     * it outlives each one, so an open terminal keeps its client across reconnects (it used to
     * hold the closed coordinator's dead client).
     */
    fun terminalClient(deviceId: String?): TerminalClient? =
        getDevice(deviceId)?.takeIf { it.isPaired }?.let(::terminalClientFor)

    private val terminalClients = ConcurrentHashMap<String, TerminalClient>()

    private fun terminalClientFor(device: Device): TerminalClient = terminalClients.computeIfAbsent(device.deviceId) { id ->
        TerminalClient(
            // Through whichever coordinator is current; none means the link is down.
            sender = { type, payload, callback ->
                webRtcCoordinators[id]?.sendTerminalMessage(type, payload, callback)
                    ?: callback.onFailure(org.desklink.mobile.transport.TransportError(org.desklink.mobile.transport.TransportErrorCode.CLOSED, "No DeskLink WebRTC session"))
            },
            sinkFactory = org.desklink.mobile.plugins.terminal.TerminalSinks.factory(this, id),
            executor = TerminalClient.newExecutor("DeskLink-Terminal-$id"),
            discard = { message, error -> Log.w("DeskLink/Terminal", message, error) },
            password = sessionPasswords.computeIfAbsent(id) { AtomicReference() },
            onJobFinished = { finished -> org.desklink.mobile.plugins.terminal.TerminalAttentionNotifier.jobFinished(this, id, finished) },
            onNoneLeft = { org.desklink.mobile.plugins.terminal.TerminalAttentionBadge.clear(id) },
        ).also { client ->
            // The live-session notification follows the attached sessions, whoever changed them.
            // The job lives exactly as long as the client (shutDownTerminalClient).
            terminalWatchers[id] = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Main + kotlinx.coroutines.SupervisorJob() + org.desklink.mobile.helpers.Guarded.handler("terminal-watch")).launch {
                client.state.map { state -> listOf(state.sessions.count { !it.gone }, state.sessions.count { it.attached && !it.gone }, state.notAllowed, state.listLoaded) }.distinctUntilChanged().collect {
                    org.desklink.mobile.plugins.screen.SessionLiveNotification.refresh(this@DeskLinkApplication, id)
                    org.desklink.mobile.ui.surfaces.DeskSurfaces.refresh(this@DeskLinkApplication)
                }
            }
        }
    }

    private val terminalWatchers = ConcurrentHashMap<String, kotlinx.coroutines.Job>()

    /** Unpair or deletion: the client's thread and its watcher both end. */
    private fun shutDownTerminalClient(deviceId: String) {
        terminalWatchers.remove(deviceId)?.cancel()
        terminalClients.remove(deviceId)?.shutdown()
    }

    fun switchRemoteScreen(deviceId: String?) {
        getDevice(deviceId)?.let { webRtcCoordinatorFor(it).switchRemoteScreen() }
    }

    /** The view of [deviceId]'s screen was cut off by its connection and is asked for again as soon as that is back. */
    fun viewResumesByItself(deviceId: String?): Boolean = deviceId != null && screenResumes[deviceId]?.get() == true

    fun stopRemoteSession(deviceId: String?) {
        getDevice(deviceId)?.let { webRtcCoordinatorFor(it).stopRemoteSession() }
    }

    /** Runs the ordered transport/session invalidation for explicit unpair. */
    @WorkerThread
    fun beginDeviceUnpair(device: Device) {
        webRtcCoordinators.remove(device.deviceId)?.closeForUnpair()
        org.desklink.mobile.plugins.screen.PhoneScreenCaptureService.endFor(this, device.deviceId)
        org.desklink.mobile.webrtc.WebRtcFeatureProfile.forgetPeer(device.deviceId)
        org.desklink.mobile.plugins.permissions.PeerPermissions.forget(device.deviceId)
        org.desklink.mobile.ui.SessionGate.forget(this, device.deviceId)
        sessionPasswords.remove(device.deviceId)?.set(null)
        screenResumes.remove(device.deviceId)?.set(false)
        shutDownTerminalClient(device.deviceId)
        device.clearWebRtcBindingsForUnpair()
        sessionManager.revokePairing(device.deviceId)
    }

    /**
     * Requests a fresh discovery/signaling bootstrap only when WebRTC recovery
     * needs it. This is intentionally not invoked for a healthy WebRTC peer;
     * recreating LAN links during ordinary screen-off events used to replace a
     * working transport generation.
     */
    fun requestBootstrapReconnect() {
        val service = BackgroundService.instance
        if (service != null) {
            service.refreshDiscovery()
        } else {
            runCatching { BackgroundService.ForceRefreshConnections(this) }
                .onFailure { error ->
                    Log.w("DeskLink/Session", "Could not request DeskLink bootstrap recovery", error)
                }
        }
    }

    private fun loadRememberedDevicesFromSettings() {
        // Log.e("BackgroundService", "Loading remembered trusted devices")
        TrustedDevices.getAllTrustedDevices(this).forEach(::loadRememberedDevice)
    }

    /** Loads the remembered device [it] from its saved settings (also used to put back a pairing a failed replace removed). */
    fun loadRememberedDevice(it: String) {
        Log.d("DeskLink", "Loading device $it")
        try {
            val device = Device(applicationContext, it)
            // Outside its validity window is logged, never a reason to unpair: after a battery drain or a
            // hand-set date the phone's clock can sit before the desk's first run, and the pairing (pinned to
            // this exact certificate) was deleted for good.
            val x509Cert = device.certificate as X509Certificate
            val now = Date()
            if (now < x509Cert.notBefore || now > x509Cert.notAfter) {
                Log.w("DeskLink", "Remembered device $it: certificate valid ${x509Cert.notBefore}..${x509Cert.notAfter}, " +
                    "outside the phone's clock; kept")
            }
            devices[it] = device
            device.addPairingCallback(devicePairingCallback)
        } catch (e: CertificateException) {
            Log.w(
                "DeskLink",
                "Couldn't load the certificate for a remembered device. Removing from trusted list.", e
            )
            TrustedDevices.removeTrustedDevice(this, it)
        }
    }

    /**
     * A link proved [device]'s identity. Paired: it is not a reset or reinstalled computer after all. Not paired, on the LAN: a
     * paired, away computer of its name and kind last seen at its address was reset or reinstalled ([ReinstalledDesks]); told once.
     */
    private fun noteReinstalled(device: Device, link: BaseLink) {
        if (device.isPaired) {
            ReinstalledDesks.clear(device.deviceId)
            return
        }
        if (link !is LanLink) return
        val fresh = PairingReplacement.Entry(device.deviceId, device.name, device.deviceType.toString(), true, true, setOfNotNull(device.lanAddress))
        val others = devices.values.filter { it !== device }.map {
            PairingReplacement.Entry(it.deviceId, it.name, it.deviceType.toString(), it.isPaired, it.isReachable, org.desklink.mobile.backends.lan.LastLanAddress.hostsOf(this, it.deviceId))
        }
        val gone = PairingReplacement.superseded(fresh, others)
        if (gone.isEmpty() || !ReinstalledDesks.mark(gone, device.deviceId)) return
        Log.i("DeskLink", "A paired computer answers under a new identity at its address: reset or reinstalled; not dialled")
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            org.desklink.mobile.ui.compose.components.DeskToast.show(this, getString(R.string.desk_reinstalled, device.name), true)
        }
        onDeviceListChanged()
    }

    /** [fresh] was just paired: its offline twins (same name and model) are unpaired, with no prompt. */
    fun dropSupersededPairings(fresh: Device) {
        fun entry(d: Device, fresh: Boolean) = PairingReplacement.Entry(
            d.deviceId, d.name, d.deviceType.toString(), d.isPaired, d.isReachable,
            addresses = if (fresh) setOfNotNull(d.lanAddress) else org.desklink.mobile.backends.lan.LastLanAddress.hostsOf(this, d.deviceId),
        )
        PairingReplacement.superseded(entry(fresh, true), devices.values.filter { it !== fresh }.map { entry(it, false) }).forEach { id ->
            Log.i("DeskLink", "Replacing the offline pairing of a computer paired again under a new identity")
            // Said, not silent: the replaced pairing is named (PAIRING-7).
            devices[id]?.name?.let { old ->
                android.os.Handler(android.os.Looper.getMainLooper()).post {
                    org.desklink.mobile.ui.compose.components.DeskToast.show(this, getString(R.string.pairing_replaced_twin, old), true)
                }
            }
            devices[id]?.unpair()
            org.desklink.mobile.helpers.ThreadHelper.execute { org.desklink.mobile.plugins.notes.NotesStore.adopt(this, id, fresh.deviceId) }
        }
    }

    private val devicePairingCallback: PairingCallback = object : PairingCallback {
        override fun incomingPairRequest() {
            onDeviceListChanged()
        }

        override fun pairingSuccessful() {
            devices.values.forEach { device ->
                if (device.isPaired) org.desklink.mobile.backends.lan.LanLinkProvider.instance?.rememberPaired(device.deviceId)
                webRtcCoordinatorFor(device).beginIfSupported()
            }
            RelayLinkProvider.instance?.onTrustChanged()
            onDeviceListChanged()
        }

        override fun pairingFailed(error: String) {
            onDeviceListChanged()
        }

        override fun unpaired(device: Device) {
            // Either side unpaired: the password belongs to that pairing.
            sessionPasswords[device.deviceId]?.set(null)
            screenResumes[device.deviceId]?.set(false)
            RelayLinkProvider.instance?.onTrustChanged()
            onDeviceListChanged()
            if (!device.isReachable) {
                scheduleForDeletion(device)
            }
        }
    }

    val connectionListener: ConnectionReceiver = object : ConnectionReceiver {
        @WorkerThread
        override fun onConnectionReceived(link: BaseLink) {
            val previousInstance = devices[link.deviceId]?.peerInstanceId
            val existing = devices[link.deviceId]
            // A refused link proves nothing: it must not register a session (closing the healthy link's
            // transport) nor report an instanceId (dropping the live WebRTC peer as "restarted").
            if (existing != null && !existing.addLink(link)) return
            val device = existing ?: run {
                Device(this@DeskLinkApplication, link).also { created ->
                    devices[link.deviceId] = created
                    created.addPairingCallback(devicePairingCallback)
                }
            }

            noteReinstalled(device, link)

            // A relay link is a bootstrap link only while no LAN link exists; it
            // stays attached otherwise, as the failover path (docs/RELAY.md §4).
            if (link is LanLink || (link is RelayLink && device.relayLink === link && !device.hasLanLink)) {
                registerBootstrapSession(device, link, previousInstance)
            }
            onDeviceListChanged()
        }

        @WorkerThread
        override fun onConnectionLost(link: BaseLink) {
            val device = devices[link.deviceId]
            Log.i("DeskLink/onConnectionLost", "removeLink, deviceId: ${link.deviceId}")
            val binding = legacyLanBindings.remove(link)
            var ended: WebRtcSessionCoordinator? = null
            synchronized(sessionLock(link.deviceId)) {
            val retainWebRtcSession = (
                device
                    ?.let { webRtcCoordinators[it.deviceId]?.shouldRetainSessionAfterBootstrapLoss() }
                    == true
            )
            val disconnectedCurrentSession = if (retainWebRtcSession) {
                Log.i(
                    "DeskLink/Session",
                    "LAN bootstrap link closed; preserving active WebRTC session for ${link.deviceId}",
                )
                false
            } else {
                binding?.let {
                    sessionManager.disconnectIfCurrent(it, DisconnectReason.NETWORK_LOST)
                } == true
            }
            if (disconnectedCurrentSession) {
                device?.setSessionTransport(null)
                // The next link's first offer waits for the next coordinator: this one is closed and would refuse it.
                device?.setControlPacketHandler(null)
                ended = device?.let { webRtcCoordinators.remove(it.deviceId) }
            }
            }
            ended?.close()
            if (device != null) {
                device.removeLink(link)
                // The LAN went away but the relay is up: carry the session over
                // at once instead of waiting for the LAN to come back.
                val relay = device.relayLink
                if (binding != null && link is LanLink && relay != null && !device.hasLanLink) {
                    registerBootstrapSession(device, relay, device.peerInstanceId)
                }
                if (!device.isReachable && !device.isPaired) {
                    scheduleForDeletion(device)
                }
            } else {
                Log.d("DeskLink/onConnectionLost", "Removing connection to unknown device")
            }
            onDeviceListChanged()
        }

        @WorkerThread
        override fun onDeviceInfoUpdated(deviceInfo: DeviceInfo) {
            val device = devices[deviceInfo.id]
            if (device == null) {
                Log.e("DeskLink", "onDeviceInfoUpdated for an unknown device")
                return
            }
            val hasChanges = device.updateDeviceInfo(deviceInfo)
            if (hasChanges) {
                webRtcCoordinatorFor(device).beginIfSupported()
                onDeviceListChanged()
            }
        }

        @WorkerThread
        override fun onConnectionReplaced(link: BaseLink) {
            if (link !is LanLink) return
            val device = devices[link.deviceId] ?: return
            val coordinator = webRtcCoordinatorFor(device)
            // A replaced link (LanLink.reset) skips onConnectionReceived, so the
            // restart check must happen here too: a desktop that died without
            // a FIN leaves its stale link in place, and the new one arrives as
            // a replacement carrying the new epoch.
            val newInstance = link.deviceInfo.instanceId
            if (DeviceInfo.peerRestarted(device.peerInstanceId, newInstance)) {
                Log.i("DeskLink/Session", "${link.deviceId} restarted; replacing its WebRTC session")
                coordinator.onPeerRestarted()
            }
            if (newInstance != null) device.peerInstanceId = newInstance
            coordinator.onBootstrapLinkReplaced()
        }
    }

    /**
     * Makes [link] the device's bootstrap session: every LAN link, and a relay
     * link while the device has no LAN link.
     *
     * A healthy WebRTC peer is kept across a replacement bootstrap link, except
     * that a LAN link always supersedes a relay-bootstrapped session: that
     * peer was negotiated for the path away from home, so coming home costs
     * one rebuild (docs/RELAY.md §4).
     */
    @WorkerThread
    private fun registerBootstrapSession(device: Device, link: BaseLink, previousInstance: String?) =
        synchronized(sessionLock(link.deviceId)) { registerBootstrapSessionLocked(device, link, previousInstance) }

    /**
     * One link of a device registered or ended at a time: a link lost while its successor registered took the coordinator the new
     * session had just been given, and the phone said "Connecting" until the next link. Taken before a coordinator's own lock, never after.
     */
    private val sessionLocks = java.util.concurrent.ConcurrentHashMap<String, Any>()
    private fun sessionLock(deviceId: String): Any = sessionLocks.computeIfAbsent(deviceId) { Any() }

    @WorkerThread
    private fun registerBootstrapSessionLocked(device: Device, link: BaseLink, previousInstance: String?) {
        val pairingState = if (device.isPaired || TrustedDevices.isTrustedDevice(this, link.deviceId)) {
            PairingState.PAIRED
        } else {
            PairingState.NOT_PAIRED
        }
        val coordinator = webRtcCoordinatorFor(device)
        val newInstance = link.deviceInfo.instanceId
        // The desktop restarted: its previous process's WebRTC peer is
        // dead, so drop ours now instead of after the 15 s silence budget.
        val restarted = DeviceInfo.peerRestarted(previousInstance, newInstance)
        if (newInstance != null) device.peerInstanceId = newInstance
        if (restarted) {
            Log.i("DeskLink/Session", "${link.deviceId} restarted; replacing its WebRTC session")
            coordinator.onPeerRestarted()
        }
        runCatching {
            val current = sessionManager.currentBinding(link.deviceId)
            val comingHome = link is LanLink && (current?.transport as? LegacyLanTransport)?.link is RelayLink
            val retainedBinding = current
                ?.takeIf { !restarted && !comingHome && coordinator.hasActiveFeatureTransport() }
            if (retainedBinding != null) {
                // A replacement bootstrap connection is signaling capacity
                // only. Re-registering it would invalidate a healthy WebRTC
                // generation and make a screen lock look like a full device
                // disconnect.
                legacyLanBindings[link] = retainedBinding
                device.setSessionTransport(retainedBinding.transport)
                Log.i(
                    "DeskLink/Session",
                    "Retaining active WebRTC session while replacing the bootstrap link for ${link.deviceId}",
                )
            } else {
                val registration = sessionManager.register(
                    link.deviceId,
                    LegacyLanTransport(link),
                    pairingState,
                )
                legacyLanBindings[link] = registration.binding
                device.setSessionTransport(registration.binding.transport)
            }
            device.setControlPacketHandler(coordinator)
            if (retainedBinding != null) {
                coordinator.onBootstrapReconnected(newLink = true)
            } else {
                coordinator.beginIfSupported()
                // A fresh path away from home: the phone offers if it initiates,
                // otherwise it asks the desktop to (docs/RELAY.md §4).
                if (link is RelayLink) coordinator.requestPeerRestart()
            }
        }.onFailure { error ->
            Log.e("DeskLink/Session", "Could not register the ${link.name} session", error)
        }
        // The first thing the desk hears on the link: this phone is listening on it, and whether it dozes.
        device.sendDozeState()
    }

    fun scheduleForDeletion(device: Device) {
        // Note: By this point the `devices` map should be the only reference to `device`, so it
        //       should get garbage collected after removing it here. However, it's easy to leak
        //       references to Device from views, preventing them from being freed. You can use the
        //       debugger to check for alive instances of `Device` after a device is supposed to be
        //       destroyed to make sure we don't have leaks. Note that you might need to trigger
        //       `Runtime.getRuntime().gc()` to actually make them disappear. If we have leaks,
        //       deleting devices from the map is actually counterproductive because each time we
        //       detect the same device, a new Device object will be created (and leaked again).
        Log.i("DeskLink", "Scheduled for deletion: $device, paired: ${device.isPaired}, reachable: ${device.isReachable}")
        ThreadHelper.execute {
            try {Thread.sleep(1000)} catch (_: InterruptedException) { }
            if (device.isReachable) {
                Log.i("DeskLink", "Not deleting device since it's reachable again: $device")
                return@execute
            }
            if (device.isPaired) {
                Log.i("DeskLink", "Not deleting device since it's still paired: $device")
                return@execute
            }
            Log.i("DeskLink", "Deleting unpaired and unreachable device: $device")
            device.removePairingCallback(devicePairingCallback)
            webRtcCoordinators.remove(device.deviceId)?.close()
            sessionPasswords.remove(device.deviceId)?.set(null)
            screenResumes.remove(device.deviceId)
            shutDownTerminalClient(device.deviceId)
            devices.remove(device.deviceId)
        }
    }

    /**
     * The device's coordinator, created on first use. A new one is attached as
     * the device's signaling handler at once: unpair closes the old one and
     * clears the handler, and re-pairing over the still-open link (QR, or
     * accepting a request) registers no new bootstrap session. Without this the
     * desktop's answers queued forever and the device read "Connecting…".
     */
    /** The live coordinator for [deviceId], if any (the camera service and its consent use it). */
    fun webRtcCoordinator(deviceId: String?): WebRtcSessionCoordinator? = deviceId?.let { webRtcCoordinators[it] }

    private fun webRtcCoordinatorFor(device: Device): WebRtcSessionCoordinator {
        var created = false
        val coordinator = webRtcCoordinators.computeIfAbsent(device.deviceId) {
            created = true
            newWebRtcCoordinator(device)
        }
        // Outside computeIfAbsent: attaching delivers queued signaling, which
        // may look the coordinator up again.
        if (created) device.setControlPacketHandler(coordinator)
        return coordinator
    }

    private fun newWebRtcCoordinator(device: Device): WebRtcSessionCoordinator =
        WebRtcSessionCoordinator(
            this,
            device,
            sessionManager,
            sessionPasswords.computeIfAbsent(device.deviceId) { AtomicReference() },
            screenResumes.computeIfAbsent(device.deviceId) { java.util.concurrent.atomic.AtomicBoolean() },
            terminalClientFor(device),
        ) { state, detail ->
            Log.i("DeskLink/WebRTC", "${device.deviceId}: $state${detail?.let { " ($it)" } ?: ""}")
            onDeviceListChanged()
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                org.desklink.mobile.plugins.screen.SessionLiveNotification.refresh(this, device.deviceId)
            }
        }

    companion object {
        /** Housekeeping (history prune, stale-notification sweep, shortcuts) waits this long after the process starts. */
        const val HOUSEKEEPING_DELAY_MS = 5_000L

        @JvmStatic
        private lateinit var _instance: DeskLinkApplication

        @JvmStatic
        fun getInstance(): DeskLinkApplication = _instance
    }
}
