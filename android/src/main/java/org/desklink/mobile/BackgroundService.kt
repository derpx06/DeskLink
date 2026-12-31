
package org.desklink.mobile

import android.Manifest
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.ConnectivityManager.NetworkCallback
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import android.util.Log
import androidx.annotation.MainThread
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import androidx.core.content.getSystemService
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LiveData
import androidx.lifecycle.ProcessLifecycleOwner
import androidx.lifecycle.MutableLiveData
import org.desklink.mobile.backends.BaseLinkProvider
import org.desklink.mobile.backends.BaseLinkProvider.ConnectionReceiver
import org.desklink.mobile.backends.lan.LanLinkProvider
import org.desklink.mobile.backends.relay.RelayLinkProvider
import org.desklink.mobile.backends.relay.RelaySettings
import org.desklink.mobile.helpers.Guarded
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.plugins.clipboard.ClipboardFloatingActivity
import org.desklink.mobile.plugins.clipboard.ClipboardPlugin
import org.desklink.mobile.plugins.share.SendFileActivity
import org.desklink.mobile.ui.MainActivity
import org.desklink.mobile.R
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * This class (still) does 3 things:
 * - Keeps the app running by creating a foreground notification.
 * - Holds references to the active LinkProviders, but doesn't handle the DeviceLink those create (the DeskLink class does that).
 * - Listens for network connectivity changes and tells the LinkProviders to re-check for devices.
 * It can be started by the DeskLinkBroadcastReceiver on some events or when the MainActivity is launched.
 */
class BackgroundService : Service() {
    private lateinit var applicationInstance: DeskLinkApplication
    private var networkCallback: NetworkCallback? = null
    private var screenReceiver: DeskLinkBroadcastReceiver? = null
    private var leavingReceiver: LeavingReceiver? = null
    private var defaultNetworkCallback: NetworkCallback? = null
    private var wifiLock: WifiManager.WifiLock? = null
    private var connectionWakeLock: PowerManager.WakeLock? = null
    private val availableNetworks = Collections.newSetFromMap(ConcurrentHashMap<Network, Boolean>())
    private val linkAddresses = ConcurrentHashMap<Network, Set<java.net.InetAddress>>()
    /**
     * Link-provider network changes close sockets and restart discovery.  That
     * work is allowed to touch TLS/network objects, so it must never run from
     * the service main thread (NetworkCallback is normally asynchronous, but
     * refresh intents and settings actions are not).
     */
    private val networkChangeExecutor: ExecutorService = Guarded.Pool(1, 1, 0, java.util.concurrent.LinkedBlockingQueue(), "DeskLink-network-change")

    private val linkProviders = mutableListOf<BaseLinkProvider>()

    private val connectedToNonCellularNetwork = MutableLiveData<Boolean>()
    /** Indicates whether device is connected over wifi / usb / (anything other than cellular) */
    val isConnectedToNonCellularNetwork: LiveData<Boolean>
        get() = connectedToNonCellularNetwork

    fun updateForegroundNotification() {
        if (NotificationHelper.isPersistentNotificationEnabled(this)) {
            // Update the foreground notification with the currently connected device list
            val notificationManager = getSystemService<NotificationManager>()
            val notification = createForegroundNotification()
            // Re-posting an identical notification only costs a binder call and a flicker: only a change of what it says goes out.
            val shown = visibleKey(notification)
            if (shown == lastForegroundKey) return
            lastForegroundKey = shown
            notificationManager?.notify(FOREGROUND_NOTIFICATION_ID, notification)
        }
    }

    /** The same from any thread: what needs attention changed (a permission given or taken back). */
    fun refreshNotification() = onDeviceConnectionStateChanged()

    private var lastForegroundKey: String? = null

    private fun registerLinkProviders() {
        // Debug "Force relay": no LAN links at all, so every
        // paired device is reached through the relay. Read at service start.
        if (!RelaySettings.forceRelay(this)) {
            linkProviders.add(LanLinkProvider(this))
            //linkProviders.add(LoopbackLinkProvider(this))
        }
        // Compiled out (BuildConfig.RELAY_ENABLED,  0.3): no relay socket, no TURN grants, no relay links.
        if (BuildConfig.RELAY_ENABLED) linkProviders.add(RelayLinkProvider(this))
    }

    private fun relayProvider(): RelayLinkProvider? = linkProviders.filterIsInstance<RelayLinkProvider>().firstOrNull()

    /**
     * The default network (the one the relay socket and media use) became a
     * different network. Reconnect the relay at once, ladder reset, and let the
     * existing recovery rebuild WebRTC once for peers that have no LAN link.
     * Debounced like [onLocalNetworkMoved]: a switch reports lost and available
     * moments apart.
     */
    private fun onDefaultNetworkChanged() {
        networkMovedDebounce.removeCallbacks(defaultNetworkTask)
        networkMovedDebounce.postDelayed(defaultNetworkTask, 1_000L)
    }

    private val defaultNetworkTask = Runnable {
        if (!initialized) return@Runnable
        runCatching { networkChangeExecutor.execute { relayProvider()?.reset(reconnect = true) } }
        applicationInstance.onDefaultNetworkMoved()
    }

    /** The app came to the foreground: a relay that gave up gets a fresh ladder. */
    private val foregroundObserver = object : DefaultLifecycleObserver {
        override fun onStart(owner: LifecycleOwner) {
            if (!initialized) return
            runCatching { networkChangeExecutor.execute { relayProvider()?.reset(reconnect = false) } }
        }
    }

    fun onNetworkChange(network: Network?) {
        if (!initialized) {
            Log.d(LOG_TAG, "ignoring onNetworkChange called before the service is initialized")
            return
        }
        Log.d(LOG_TAG, "onNetworkChange")
        runCatching {
            networkChangeExecutor.execute {
                if (!initialized) return@execute
                for (linkProvider in linkProviders) {
                    runCatching { linkProvider.onNetworkChange(network) }
                        .onFailure { error ->
                            Log.w(LOG_TAG, "Link-provider network refresh failed", error)
                        }
                }
            }
        }.onFailure { error ->
            // A refresh can race service teardown. The service is already
            // stopping in this case, so dropping this refresh is safer than
            // surfacing RejectedExecutionException to Android.
            Log.d(LOG_TAG, "Ignoring network refresh during service shutdown", error)
        }
    }

    /** Unicasts this device's identity to one address (QR pairing's host hint). */
    fun sendIdentityTo(address: java.net.InetAddress) {
        networkChangeExecutor.execute {
            linkProviders.filterIsInstance<org.desklink.mobile.backends.lan.LanLinkProvider>()
                .forEach { it.sendUdpIdentityPacket(listOf(address), null) }
        }
    }

    /** Re-announces on every provider without dropping any link. */
    fun refreshDiscovery() {
        if (!initialized) return
        runCatching {
            networkChangeExecutor.execute {
                if (!initialized) return@execute
                for (linkProvider in linkProviders) {
                    runCatching { linkProvider.refreshDiscovery() }
                        .onFailure { Log.w(LOG_TAG, "Link-provider discovery refresh failed", it) }
                }
            }
        }.onFailure { Log.d(LOG_TAG, "Ignoring discovery refresh during service shutdown", it) }
    }

    /** A LAN network came up or back: each provider re-announces, and the LAN one dials its desks on it. */
    private fun networkAvailable(network: Network) {
        if (!initialized) return
        runCatching {
            networkChangeExecutor.execute {
                if (!initialized) return@execute
                for (linkProvider in linkProviders) {
                    runCatching { linkProvider.onNetworkAvailable(network) }
                        .onFailure { Log.w(LOG_TAG, "Link-provider network-available failed", it) }
                }
            }
        }.onFailure { Log.d(LOG_TAG, "Ignoring network-available during service shutdown", it) }
    }

    /**
     * This phone lost [gone]. The network the links run over: everything is rebuilt at once. Another one (a USB adapter
     * unplugged, a second network left): the links are fine, and dropping them ended whatever was running, a screen share too.
     * The peers are only asked for a sign of life, in case one of them did use it.
     */
    private fun onAddressesGone(gone: Set<java.net.InetAddress>) {
        if (linkProviders.filterIsInstance<org.desklink.mobile.backends.lan.LanLinkProvider>().any { it.usesAnyOf(gone) }) {
            onLocalNetworkMoved(null)
        } else {
            org.desklink.mobile.helpers.ThreadHelper.execute { runCatching { applicationInstance.onScreenOn() } }
        }
    }

    /**
     * The interface the links and WebRTC candidates were bound to is gone or
     * re-addressed: drop the LAN links, re-announce, and rebuild WebRTC now
     * rather than waiting out its 15 s silence budget.
     */
    private fun onLocalNetworkMoved(network: Network?) {
        // Debounced: a make-before-break switch reports onAvailable(new) then
        // onLost(old) moments apart, and acting on each rebuilt everything twice.
        networkMovedDebounce.removeCallbacks(networkMovedTask)
        networkMovedDebounce.postDelayed(networkMovedTask, 1_000L)
    }

    private val networkMovedDebounce = android.os.Handler(android.os.Looper.getMainLooper())
    private val networkMovedTask = Runnable {
        if (!initialized) return@Runnable
        onNetworkChange(null)
        applicationInstance.onLocalNetworkMoved()
    }

    fun addConnectionListener(connectionReceiver: ConnectionReceiver) {
        for (linkProvider in linkProviders) {
            linkProvider.addConnectionReceiver(connectionReceiver)
        }
    }

    fun removeConnectionListener(connectionReceiver: ConnectionReceiver) {
        for (linkProvider in linkProviders) {
            linkProvider.removeConnectionReceiver(connectionReceiver)
        }
    }

    /** Created in safe mode (three crashes in two minutes): nothing was set up, and nothing is torn down. */
    private var safeStart = false

    /** This will called only once, even if we launch the service intent several times */
    @MainThread
    override fun onCreate() {
        super.onCreate()
        Log.d("DeskLink/BgService", "onCreate")
        // Before anything is started or registered (the sticky restart of a crashing service is what makes the loop).
        if (org.desklink.mobile.helpers.CrashLoop.safeMode(this)) { safeStart = true; return }
        this.applicationInstance = DeskLinkApplication.getInstance()
        instance = this
        org.desklink.mobile.helpers.ServiceWatchdog.onServiceStarted(this)
        // Access is on but the listener is not bound (killed, crashed): ask Android to bind it again, off the main thread.
        kotlin.concurrent.thread(name = "listener-rebind") { org.desklink.mobile.helpers.ListenerRebind.requestIfNeeded(applicationContext) }
        // The update check refreshes its cache about daily, UI-free, and fails silently (docs/UPDATES.md 4.1).
        org.desklink.mobile.update.UpdateRuntime.startBackground(this)
        // Android binds the accessibility service within a second or two of the process starting; still unbound after
        // that, when it ran before, means the system stopped it (ColorOS: every force stop and update). Said once.
        android.os.Handler(mainLooper).postDelayed({
            org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity.tellIfStopped(this)
        }, 10_000)

        DeskLinkApplication.getInstance().addDeviceListChangedCallback(
            "BackgroundService",
            this::onDeviceConnectionStateChanged,
        )

        // Register screen on listener
        val filter = IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF); addAction(Intent.ACTION_USER_PRESENT) }
        // See: https://developer.android.com/reference/android/net/ConnectivityManager.html#CONNECTIVITY_ACTION
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            filter.addAction(ConnectivityManager.CONNECTIVITY_ACTION)
        }
        screenReceiver = DeskLinkBroadcastReceiver()
        registerReceiver(screenReceiver, filter)
        // Wi-Fi switching off, airplane mode: the desk is told before the radio goes (best effort).
        leavingReceiver = LeavingReceiver()
        registerReceiver(
            leavingReceiver,
            IntentFilter(WifiManager.WIFI_STATE_CHANGED_ACTION).apply { addAction(Intent.ACTION_AIRPLANE_MODE_CHANGED) },
        )

        // Watch for changes on all network connections except cellular networks
        val networkRequestBuilder = createNonCellularNetworkRequestBuilder()
        val connectivityManager = this.getSystemService<ConnectivityManager>()
        val callback = object : NetworkCallback() {

            // All callbacks runs on a dedicated thread that isn't the main thread

            // VPNs are ignored: they come and go without moving the LAN
            // interface, and reacting to them tore down healthy sessions.
            private fun isVpn(network: Network) = connectivityManager
                ?.getNetworkCapabilities(network)
                ?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true

            override fun onAvailable(network: Network) {
                Log.i("BackgroundService", "Valid network available")
                availableNetworks.add(network)
                leaseRecheck.removeCallbacks(networkLostReport)
                connectedToNonCellularNetwork.postValue(availableNetworks.isNotEmpty())
                // A new network next to the current one (make-before-break
                // Wi-Fi, ethernet) moves nothing that exists: announce on it,
                // drop nothing. Previously only the *first* network did
                // anything, so a switch never triggered discovery at all.
                // Wi-Fi back after a drop: dial the desks on it at once
                // rather than wait for a desk to notice its stale socket (F20).
                if (!isVpn(network)) networkAvailable(network)
            }

            override fun onLost(network: Network) {
                Log.i("BackgroundService", "Valid network lost")
                availableNetworks.remove(network)
                connectedToNonCellularNetwork.postValue(availableNetworks.isNotEmpty())
                // The last network: the desk is told (a network next to it that stays means nothing is leaving).
                // Debounced: a roam is onLost then onAvailable about a second apart and nothing leaves.
                if (availableNetworks.isEmpty()) {
                    leaseRecheck.removeCallbacks(networkLostReport)
                    leaseRecheck.postDelayed(networkLostReport, NETWORK_LOST_REPORT_DELAY_MS)
                }
                // Any lost LAN network may have carried the links. Capabilities
                // can't be read for a lost network, so the address map decides:
                // VPNs never get an entry (see onLinkPropertiesChanged).
                linkAddresses.remove(network)?.let(::onAddressesGone)
            }

            override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
                if (isVpn(network)) return
                // IPv4 only: the LAN path is IPv4, while IPv6 privacy addresses
                // rotate and router advertisements add some late — counting
                // those tore down healthy links for nothing.
                val addresses = properties.linkAddresses
                    .map { it.address }
                    .filterIsInstance<java.net.Inet4Address>()
                    .toSet()
                val previous = linkAddresses.put(network, addresses)
                // The first report just records the baseline. A later change
                // is a DHCP renewal or roam that re-addressed the interface.
                if (previous == null || previous == addresses) return
                Log.i("BackgroundService", "Local address changed")
                val gone = previous - addresses
                // An address gained takes nothing away: the links stay, and the new one is announced.
                if (gone.isEmpty()) networkAvailable(network) else onAddressesGone(gone)
            }
        }
        networkCallback = callback
        connectivityManager?.registerNetworkCallback(networkRequestBuilder.build(), callback)

        val defaultCallback = object : NetworkCallback() {
            // Registration reports the current default first: that is the baseline, not a change.
            private var current: Network? = null

            override fun onAvailable(network: Network) {
                val previous = current
                current = network
                if (previous != null && previous != network) onDefaultNetworkChanged()
            }

            override fun onLost(network: Network) {
                if (network == current) {
                    current = null
                    onDefaultNetworkChanged()
                }
            }
        }
        defaultNetworkCallback = defaultCallback
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            connectivityManager?.registerDefaultNetworkCallback(defaultCallback)
        }
        ProcessLifecycleOwner.get().lifecycle.addObserver(foregroundObserver)

        registerLinkProviders()
        addConnectionListener(applicationInstance.connectionListener) // Link Providers need to be already registered
        for (linkProvider in linkProviders) {
            linkProvider.onStart()
        }
        initialized = true
        updateConnectionPowerLease()
    }

    /**
     * Called from link, coordinator and pairing threads: the notification and the locks are the main
     * looper's (two threads at once each created a Wi-Fi lock, and one was never released), and a burst
     * of changes is one update.
     */
    private fun onDeviceConnectionStateChanged() {
        leaseRecheck.removeCallbacks(stateChangedTask)
        leaseRecheck.post(stateChangedTask)
    }

    @Volatile private var destroyed = false

    private val stateChangedTask = Runnable {
        // Posted before onDestroy and run after it: a destroyed service must not bring its notification or locks back.
        if (destroyed) return@Runnable
        updateForegroundNotification()
        updateConnectionPowerLease()
    }

    /**
     * A partial wake lock only while something is really being done: a terminal attached, the desk
     * screen viewed or controlled, this phone's screen shared, or a file moving. Never merely for
     * being connected: an always-held lock is what ColorOS's GuardElf killed the app for
     * ("guardelf_wakelock"), and OEM freezers release it anyway. Each hold has a timeout and is
     * renewed while the work lasts, so a missed release cannot keep the CPU up.
     *
     * The check runs on a main-thread Handler, which does not wake a sleeping phone: while asleep
     * nothing is checked, and nothing needs to be.
     */
    private fun updateConnectionPowerLease() {
        // Run after onDestroy it would take the locks again and reschedule itself for good.
        if (destroyed || !::applicationInstance.isInitialized) return
        val working = applicationInstance.devices.values.any { device -> device.isPaired && hasActiveWork(device) }
        if (working) acquireWorkWakeLock() else releaseConnectionWakeLock()
        // Notification access that is allowed but not bound (an OEM after a force stop or an update) is asked for again at every look; rate limited inside.
        // A thread only when there is something to ask for (it ran every 20 s, forever, for nothing).
        if (runCatching { org.desklink.mobile.helpers.ListenerRebind.allowedButUnbound(applicationContext) }.getOrDefault(false)) {
            kotlin.concurrent.thread(name = "listener-rebind") { runCatching { org.desklink.mobile.helpers.ListenerRebind.requestIfNeeded(applicationContext) } }
        }
        // The Wi-Fi radio is kept in its low-latency mode only while work needs it (and never held for a service that merely sits).
        if (working) acquireWifiLock() else releaseWifiLock()
        leaseRecheck.removeCallbacks(leaseRecheckTask)
        leaseRecheck.postDelayed(leaseRecheckTask, WORK_LEASE_CHECK_MS)
    }

    private fun hasActiveWork(device: org.desklink.mobile.Device): Boolean {
        val id = device.deviceId
        val screen = device.getPlugin(org.desklink.mobile.plugins.screen.ScreenControlPlugin::class.java)
        return isActiveWork(
            terminalAttached = applicationInstance.terminalClient(id)?.state?.value?.sessions?.any { it.attached && !it.gone } == true,
            deskScreen = screen?.remoteLive == true,
            phoneScreenShared = org.desklink.mobile.plugins.screen.PhoneScreenCaptureService.sharingDeviceId == id,
            transferring = org.desklink.mobile.plugins.share.TransferProgress.visibleFor(id)?.let {
                bytesMoving(it.finished, it.resuming, it.updatedAt, android.os.SystemClock.elapsedRealtime())
            } == true || org.desklink.mobile.plugins.folders.BucketEngine.moving(id),
            gliding = org.desklink.mobile.plugins.inputdevicesreceiver.Glide.activeDesk == id,
            screenOn = getSystemService<PowerManager>()?.isInteractive != false,
        )
    }

    private val leaseRecheck = android.os.Handler(android.os.Looper.getMainLooper())

    /** The last network stayed gone for [NETWORK_LOST_REPORT_DELAY_MS]: the desk is told (never while a network is back). */
    private val networkLostReport = Runnable {
        if (availableNetworks.isEmpty()) LeavingReport.shared.report("network-lost")
    }
    private val leaseRecheckTask = Runnable { updateConnectionPowerLease() }

    /** The screen went off, or a share or view began or ended: the locks follow now, not at the next check. */
    fun recheckPowerLease() {
        leaseRecheck.post(leaseRecheckTask)
    }

    private fun acquireWorkWakeLock() {
        val powerManager = getSystemService<PowerManager>() ?: return
        val lock = connectionWakeLock ?: powerManager
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "DeskLink:active-work")
            .apply { setReferenceCounted(false) }
            .also { connectionWakeLock = it }
        // Re-arms the timeout on every check while the work lasts.
        runCatching { lock.acquire(WORK_LEASE_MS) }
            .onFailure { error -> Log.w(LOG_TAG, "Could not acquire DeskLink work wake lock", error) }
    }

    private fun releaseConnectionWakeLock() {
        connectionWakeLock?.let { lock ->
            if (lock.isHeld) {
                runCatching { lock.release() }
                    .onFailure { error -> Log.w(LOG_TAG, "Could not release DeskLink work wake lock", error) }
            }
        }
    }

    fun changePersistentNotificationVisibility(visible: Boolean) {
        if (visible) {
            lastForegroundKey = null // it may have been removed: post it again
            updateForegroundNotification()
        }
        else {
            // Android requires a foreground service to keep its user-visible
            // notification while it owns a persistent LAN connection. The
            // notification channel may be hidden by the user, but dropping
            // foreground mode makes screen-off/OEM process killing likely.
            updateForegroundNotification()
        }
    }

    private var wifiLockLowLatency = false

    /** Safety net: the Wi-Fi lock has no timeout of its own, so a recheck that never comes cannot keep it past one lease. */
    private val wifiLockExpiry = Runnable { releaseWifiLock() }

    private fun releaseWifiLock() {
        leaseRecheck.removeCallbacks(wifiLockExpiry)
        wifiLock?.let { lock -> if (lock.isHeld) runCatching { lock.release() } }
        wifiLock = null
    }

    /** Whether work that is held for its latency (a screen, glide) is going on; a terminal or a file only needs the radio awake. */
    private fun needsLowLatencyWifi(): Boolean {
        val screenOn = getSystemService<PowerManager>()?.isInteractive != false
        return applicationInstance.devices.values.any { device ->
            device.isPaired && wifiLatencyWork(
                deskScreen = device.getPlugin(org.desklink.mobile.plugins.screen.ScreenControlPlugin::class.java)?.remoteLive == true,
                phoneScreenShared = org.desklink.mobile.plugins.screen.PhoneScreenCaptureService.sharingDeviceId == device.deviceId,
                gliding = org.desklink.mobile.plugins.inputdevicesreceiver.Glide.activeDesk == device.deviceId,
                screenOn = screenOn,
            )
        }
    }

    private fun acquireWifiLock() {
        val lowLatency = needsLowLatencyWifi()
        // Called on every lease check while work lasts: the expiry is pushed out each time, never left to run out under live work.
        leaseRecheck.removeCallbacks(wifiLockExpiry)
        leaseRecheck.postDelayed(wifiLockExpiry, WORK_LEASE_MS)
        if (wifiLock?.isHeld == true) {
            if (wifiLockLowLatency == lowLatency) return
            releaseWifiLock() // the mode changed (a share began or ended): hold the one the work needs
            leaseRecheck.postDelayed(wifiLockExpiry, WORK_LEASE_MS)
        }
        val wifiManager = getSystemService<WifiManager>() ?: return
        if (!wifiManager.isWifiEnabled) return
        wifiLockLowLatency = lowLatency
        wifiLock = wifiManager.createWifiLock(wifiLockMode(Build.VERSION.SDK_INT, lowLatency), "DeskLink:lan").apply {
            setReferenceCounted(false)
            acquire()
        }
    }

    private fun createForegroundNotification(): Notification {
        // Why is this needed: https://developer.android.com/guide/components/services#Foreground

        val connectedDevices = mutableListOf<String>()
        val connectedDeviceIds = mutableListOf<String>()
        // Safe mode (onCreate returned early) has no application instance: the "no devices" notification.
        val devices = if (::applicationInstance.isInitialized) applicationInstance.devices.values else emptyList()
        for (device in devices) {
            // Features flowing, not just a bootstrap link: "Connected" is said only when it is true (CONNECTION-4).
            if (device.hasActiveWebRtcFeatureTransport && device.isPaired) {
                connectedDeviceIds.add(device.deviceId)
                connectedDevices.add(device.name)
            }
        }

        val intent = Intent(this, MainActivity::class.java)
        if (connectedDeviceIds.size == 1) {
            // Force open screen of the only connected device
            intent.putExtra(MainActivity.EXTRA_DEVICE_ID, connectedDeviceIds[0])
        }

        val pi = PendingIntent.getActivity(this, 0, intent, UPDATE_IMMUTABLE_FLAGS)
        val notification = NotificationCompat.Builder(this, NotificationHelper.Channels.PERSISTENT).apply {
            setSmallIcon(R.drawable.ic_notification)
            setOngoing(true)
            setContentIntent(pi)
            setPriority(NotificationCompat.PRIORITY_MIN) //MIN so it's not shown in the status bar before Oreo, on Oreo it will be bumped to LOW
            setShowWhen(false)
            setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            setAutoCancel(false)
            setGroup("BackgroundService")
        }

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            // Pre-oreo, the notification will have an empty title line without this
            notification.setContentTitle(getString(R.string.app_name))
        }

        // One line when something needs the person (docs/HEALTH.md): the count first, the connection after it.
        val attention = if (::applicationInstance.isInitialized) org.desklink.mobile.plugins.permissions.LocalHealth.attention(this).size else 0
        val attentionLine = when {
            attention == 1 -> getString(R.string.health_attention_one)
            attention > 1 -> getString(R.string.health_attention_many, attention)
            else -> null
        }
        if (attentionLine != null) {
            val open = Intent(this, MainActivity::class.java).putExtra(MainActivity.EXTRA_SETTINGS_PAGE, org.desklink.mobile.ui.compose.screen.settings.SettingsPage.PERMISSIONS)
            notification.addAction(0, getString(R.string.health_attention_title), PendingIntent.getActivity(this, 5, open, UPDATE_IMMUTABLE_FLAGS))
        }
        if (connectedDevices.isEmpty()) {
            notification.setContentText(attentionLine ?: getString(R.string.foreground_notification_no_devices))
        }
        else {
            notification.setContentText(attentionLine ?: getString(R.string.foreground_notification_devices, connectedDevices.joinToString(", ")))

            val powerManager = getSystemService<PowerManager>()
            val ignoresBatteryOptimizations = powerManager
                ?.isIgnoringBatteryOptimizations(packageName)
                ?: false
            if (
                BackgroundExecutionPolicy.shouldOfferBatteryExemption(
                    hasConnectedDevice = true,
                    ignoresBatteryOptimizations = ignoresBatteryOptimizations,
                )
            ) {
                val exemptionIntent = Intent(
                    Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                    Uri.parse("package:$packageName"),
                )
                val exemptionPendingIntent = PendingIntent.getActivity(
                    this,
                    4,
                    exemptionIntent,
                    UPDATE_IMMUTABLE_FLAGS,
                )
                notification.addAction(
                    0,
                    getString(R.string.foreground_notification_allow_background),
                    exemptionPendingIntent,
                )
            }

            // Adding an action button to send clipboard manually in Android 10 and later.
            if (!ClipboardPlugin.canSyncAutomatically(this)) {
                val sendClipboard = ClipboardFloatingActivity.getIntent(this, true)
                val sendPendingClipboard = PendingIntent.getActivity(this, 3, sendClipboard, UPDATE_IMMUTABLE_FLAGS)
                notification.addAction(0, getString(R.string.foreground_notification_send_clipboard), sendPendingClipboard)
            }

            if (connectedDeviceIds.size == 1) {
                val deviceId = connectedDeviceIds[0]
                val device = DeskLinkApplication.getInstance().getDevice(deviceId)
                if (device != null) {
                    // Adding two action buttons only when there is a single device connected.
                    // Setting up Send File Intent.
                    val sendFile = Intent(this, SendFileActivity::class.java)
                    sendFile.putExtra("deviceId", deviceId)
                    val sendPendingFile = PendingIntent.getActivity(this, 1, sendFile, UPDATE_IMMUTABLE_FLAGS)
                    notification.addAction(0, getString(R.string.send_files), sendPendingFile)
                }
            }
        }
        return notification.build()
    }

    /** Set once startForeground succeeded: a start Android refused is not "the service stopped" (no notice, no report to the desk). */
    private var foregroundStarted = false

    override fun onDestroy() {
        Log.d("DeskLink/BgService", "onDestroy")
        if (safeStart) return super.onDestroy()
        org.desklink.mobile.update.UpdateRuntime.stopBackground()
        // Only a service that reached startForeground (a refused one ends in stopSelf with nothing set up and nothing to tell).
        val wasInitialized = initialized && foregroundStarted
        org.desklink.mobile.helpers.ServiceWatchdog.clearRunning(applicationContext)
        initialized = false
        // First, before the providers are stopped below: the desk checks the link now. Written on a
        // thread of its own, waited for at most DESTROY_WAIT_MS (best effort, bounded on main).
        leaseRecheck.removeCallbacks(networkLostReport)
        // The home-screen widgets stop saying "Connected" at once (taps are re-checked live, the picture only lied).
        if (wasInitialized) runCatching { org.desklink.mobile.ui.surfaces.DeskSurfaces.refresh(applicationContext) }
        if (reportsOnDestroy(wasInitialized)) org.desklink.mobile.helpers.ServiceWatchdog.onServiceStopped(applicationContext)
        if (reportsOnDestroy(wasInitialized)) LeavingReport.shared.report("service-stopped", LeavingReport.DESTROY_WAIT_MS)
        screenReceiver?.let { runCatching { unregisterReceiver(it) } }
        screenReceiver = null
        leavingReceiver?.let { runCatching { unregisterReceiver(it) } }
        leavingReceiver = null
        leaseRecheck.removeCallbacks(leaseRecheckTask)
        destroyed = true
        leaseRecheck.removeCallbacks(stateChangedTask)
        networkMovedDebounce.removeCallbacks(networkMovedTask)
        networkCallback?.let { callback ->
            getSystemService<ConnectivityManager>()?.unregisterNetworkCallback(callback)
        }
        networkCallback = null
        defaultNetworkCallback?.let { callback ->
            runCatching { getSystemService<ConnectivityManager>()?.unregisterNetworkCallback(callback) }
        }
        defaultNetworkCallback = null
        ProcessLifecycleOwner.get().lifecycle.removeObserver(foregroundObserver)
        networkMovedDebounce.removeCallbacks(defaultNetworkTask)
        availableNetworks.clear()
        // Provider shutdown closes sockets and TLS streams. Keep it off the
        // service main thread as well; stopping a foreground service can race
        // with a network callback and Android rejects TLS I/O on main.
        val providersToStop = linkProviders.toList()
        runCatching {
            networkChangeExecutor.execute {
                providersToStop.forEach { linkProvider ->
                    runCatching { linkProvider.onStop() }
                        .onFailure { error ->
                            Log.w(LOG_TAG, "Link-provider shutdown failed", error)
                        }
                }
            }
        }.onFailure { error ->
            Log.d(LOG_TAG, "Link providers were already stopping", error)
        }
        networkChangeExecutor.shutdown()
        releaseWifiLock()
        leaseRecheck.removeCallbacks(leaseRecheckTask)
        releaseConnectionWakeLock()
        connectionWakeLock = null
        DeskLinkApplication.getInstance().removeDeviceListChangedCallback("BackgroundService")
        instance = null
        super.onDestroy()
    }

    override fun onBind(intent: Intent): IBinder? = null

    /**
     * The task was swiped away. The foreground service usually lives on; when the process is about
     * to be killed (ColorOS) it does not, and the desk should hear so. A phone that stays answers
     * the desk's probe and nothing changes.
     */
    override fun onTaskRemoved(rootIntent: Intent?) {
        LeavingReport.shared.report("task-removed")
        super.onTaskRemoved(rootIntent)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        Log.d(LOG_TAG, "onStartCommand")
        if (org.desklink.mobile.helpers.CrashLoop.safeMode(this)) {
            // Three crashes in two minutes: do not start the features again by ourselves. The report is offered; opening the app
            // is the person's own start and clears this.
            Log.w(LOG_TAG, "Safe mode after repeated crashes: the service stays down")
            runCatching { org.desklink.mobile.helpers.CrashReporter.offerPendingReport(this) }
            // A sticky restart after the crashes can be a background start, where startForeground is refused
            // (ForegroundServiceStartNotAllowedException): that must not be the next crash.
            runCatching {
                startForeground(FOREGROUND_NOTIFICATION_ID, createForegroundNotification())
                stopForeground(STOP_FOREGROUND_REMOVE)
            }.onFailure { Log.w(LOG_TAG, "Couldn't startForeground in safe mode", it) }
            stopSelf()
            return START_NOT_STICKY
        }
        if (safeStart) {
            // Created in safe mode and started again after the person opened the app: nothing was set up on this
            // instance. Enter the foreground the start owes, then stop; the next start creates a working instance.
            runCatching {
                startForeground(FOREGROUND_NOTIFICATION_ID, createForegroundNotification())
                stopForeground(STOP_FOREGROUND_REMOVE)
            }.onFailure { Log.w(LOG_TAG, "Couldn't startForeground after safe mode", it) }
            stopSelf()
            return START_NOT_STICKY
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            try {
                startForeground(FOREGROUND_NOTIFICATION_ID, createForegroundNotification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
            } catch (e: IllegalStateException) { // To catch ForegroundServiceStartNotAllowedException
                Log.w("BackgroundService", "Couldn't startForeground", e)
                // A start made with startForegroundService that never reaches startForeground is likely to end in the
                // framework's ForegroundServiceDidNotStartInTimeException (a crash that feeds CrashLoop; whether a refused
                // call clears the pending requirement depends on the Android version): stop, as the safe-mode branch above
                // does. Unlike that branch this cannot call startForeground first (it was just refused), so the service
                // stops without ever having been foreground. The next start from a foreground state brings it back.
                stopSelf()
                return START_NOT_STICKY
            }
        }
        else {
            startForeground(FOREGROUND_NOTIFICATION_ID, createForegroundNotification())
        }
        foregroundStarted = true
        // The service (re)started: whatever Android changed meanwhile (battery, notifications) is told to the computers.
        org.desklink.mobile.plugins.permissions.PermissionsReporter.reportAll()
        // Screen-on and connectivity broadcasts only re-announce. They used to
        // drop every LAN link on each unlock, killing in-flight negotiations
        // while the desktop ignored our beacon for up to 15 s.
        if (intent != null && intent.getBooleanExtra("refresh", false)) {
            refreshDiscovery()
        }
        updateConnectionPowerLease()
        return START_STICKY
    }

    companion object {
        const val LOG_TAG = "DeskLink/BackgroundService"

        const val UPDATE_IMMUTABLE_FLAGS = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        private const val FOREGROUND_NOTIFICATION_ID = 1

        /** What a notification shows: its title, text and button labels. */
        fun visibleKey(notification: android.app.Notification): String = listOf(
            notification.extras.getCharSequence(android.app.Notification.EXTRA_TITLE),
            notification.extras.getCharSequence(android.app.Notification.EXTRA_TEXT),
            notification.extras.getCharSequence(android.app.Notification.EXTRA_BIG_TEXT),
            notification.actions?.joinToString("|") { it.title.toString() },
        ).joinToString("\u0000")

        /** One hold lasts at most this long; renewed every [WORK_LEASE_CHECK_MS] while working. */
        /** How long the last network must stay gone before the desk is told (a roam is onLost then onAvailable ~1 s apart). */
        const val NETWORK_LOST_REPORT_DELAY_MS = 1_500L
        const val WORK_LEASE_MS = 60_000L
        const val WORK_LEASE_CHECK_MS = 20_000L

        /** Bytes are moving: not finished, not waiting for the computer to come back (a resuming send holds nothing), and progress seen lately. */
        const val PROGRESS_LEASE_MS = 5 * 60_000L
        fun bytesMoving(finished: Boolean, resuming: Boolean, updatedAt: Long, now: Long): Boolean =
            !finished && !resuming && now - updatedAt < PROGRESS_LEASE_MS

        /** Work that needs the CPU with the screen off; being connected is not work. */
        /**
         * Work that is only for someone looking at this phone (a terminal, the desk's screen, this screen shown, glide)
         * counts only while the screen is on: a terminal left attached at screen off used to renew the wake lock (and the
         * Wi-Fi lock) for hours. Its output waits in the desk's ring and catches up when the phone wakes. A moving file is
         * work whatever the screen does.
         */
        fun isActiveWork(terminalAttached: Boolean, deskScreen: Boolean, phoneScreenShared: Boolean, transferring: Boolean, gliding: Boolean = false, screenOn: Boolean = true): Boolean =
            transferring || (screenOn && (terminalAttached || deskScreen || phoneScreenShared || gliding))

        /** Low latency is for someone looking at a screen or gliding; the screen-off case holds nothing of it (see [isActiveWork]). */
        fun wifiLatencyWork(deskScreen: Boolean, phoneScreenShared: Boolean, gliding: Boolean, screenOn: Boolean): Boolean =
            screenOn && (deskScreen || phoneScreenShared || gliding)

        /** FULL_LOW_LATENCY costs power: only latency work gets it, a terminal or a file transfer holds the plain high-performance mode. */
        @Suppress("DEPRECATION")
        fun wifiLockMode(sdk: Int, lowLatency: Boolean): Int =
            if (lowLatency && sdk >= Build.VERSION_CODES.Q) WifiManager.WIFI_MODE_FULL_LOW_LATENCY
            else WifiManager.WIFI_MODE_FULL_HIGH_PERF

        @JvmStatic
        var instance: BackgroundService? = null
            private set

        private var initialized = false

        private fun createNonCellularNetworkRequestBuilder(): NetworkRequest.Builder {
            return NetworkRequest.Builder().apply {
                addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                addTransportType(NetworkCapabilities.TRANSPORT_VPN)
                addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET)
                if (Build.VERSION.SDK_INT > Build.VERSION_CODES.O) {
                    addTransportType(NetworkCapabilities.TRANSPORT_WIFI_AWARE)
                }
                if (Build.VERSION.SDK_INT > Build.VERSION_CODES.S) {
                    addTransportType(NetworkCapabilities.TRANSPORT_USB)
                    addTransportType(NetworkCapabilities.TRANSPORT_LOWPAN)
                }
            }
        }

        fun Start(context: Context) {
            Log.d(LOG_TAG, "Start")
            startRefusable(context, Intent(context, BackgroundService::class.java))
        }

        /** Android 12+ refuses the start when the app is not in front at that instant (ForegroundServiceStartNotAllowedException): logged, the next start tries again. */
        private fun startRefusable(context: Context, intent: Intent) {
            try {
                ContextCompat.startForegroundService(context, intent)
            } catch (e: IllegalStateException) {
                Log.w(LOG_TAG, "Foreground start refused: ${e.javaClass.simpleName}")
            }
        }

        @JvmStatic
        fun ForceRefreshConnections(context: Context) {
            Log.d(LOG_TAG, "ForceRefreshConnections")
            // Already running (and so already foreground): no start command, no foreground notification churn.
            instance?.let { service ->
                service.refreshDiscovery()
                return
            }
            val intent = Intent(context, BackgroundService::class.java)
            intent.putExtra("refresh", true)
            startRefusable(context, intent)
        }
    }
}

/** Pure policy kept separate from Android services so its behavior is unit-testable. */
internal object BackgroundExecutionPolicy {
    fun shouldOfferBatteryExemption(
        hasConnectedDevice: Boolean,
        ignoresBatteryOptimizations: Boolean,
    ): Boolean = hasConnectedDevice && !ignoresBatteryOptimizations
}
