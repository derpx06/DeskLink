
package org.desklink.mobile.backends.lan

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdManager.DiscoveryListener
import android.net.nsd.NsdManager.RegistrationListener
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import android.net.wifi.WifiManager.MulticastLock
import android.util.Log
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.helpers.DeviceHelper.deviceType
import org.desklink.mobile.helpers.DeviceHelper.getDeviceId
import org.desklink.mobile.helpers.DeviceHelper.getDeviceName
import java.net.InetAddress

class MdnsDiscovery {
    private val context: Context
    private val lanLinkProvider: LanLinkProvider
    private val mNsdManager: NsdManager
    private var registrationListener: RegistrationListener? = null
    private var discoveryListener: DiscoveryListener? = null
    private val multicastLock: MulticastLock
    private val mNsdResolveQueue: NsdResolveQueue

    constructor(context: Context, lanLinkProvider: LanLinkProvider) {
        this.context = context
        this.lanLinkProvider = lanLinkProvider
        this.mNsdManager = context.getSystemService(Context.NSD_SERVICE) as NsdManager
        this.mNsdResolveQueue = NsdResolveQueue(this.mNsdManager)
        val wifiManager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        multicastLock = wifiManager.createMulticastLock("deskLinkMdnsMulticastLock")
    }

    /**
     * The multicast lock keeps Wi-Fi from filtering multicast (a battery cost) and is needed only to find a computer. While a LAN
     * link is up it is let go; discovery goes on, and the lock is taken again when the last link goes or the network changes.
     */
    @Volatile private var linkUp = false

    internal val lockHeld: Boolean get() = multicastLock.isHeld

    /** Decides under the lock, so a link that comes or goes meanwhile cannot leave it wrong: held while any paired computer has no link. */
    @Synchronized
    fun updateLinkState(allLinked: () -> Boolean) = setLinkUp(allLinked())

    @Synchronized
    fun setLinkUp(up: Boolean) {
        linkUp = up
        if (discoveryListener == null) return
        if (up && multicastLock.isHeld) multicastLock.release()
        if (!up && !multicastLock.isHeld) multicastLock.acquire()
    }

    fun startDiscovering() {
        if (discoveryListener == null) {
            if (!linkUp) multicastLock.acquire()
            discoveryListener = createDiscoveryListener()
            mNsdManager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, discoveryListener)
        }
    }

    fun stopDiscovering() {
        if (discoveryListener == null) {
            return
        }
        try {
            mNsdManager.stopServiceDiscovery(discoveryListener)
        } catch (_: IllegalArgumentException) {
            // Ignore "listener not registered" exception
        }
        // Released outside the try. "listener not registered" is the normal
        // case this catch exists for, and releasing inside it meant the lock
        // was skipped while the listener was still cleared below. The lock is
        // reference counted and onNetworkChange stops and starts discovery on
        // every network change, so the count ratcheted up for the life of the
        // process and Wi-Fi multicast filtering stayed off — a steady, silent
        // battery drain.
        if (multicastLock.isHeld) {
            multicastLock.release()
        }
        discoveryListener = null
    }

    /** Whether this phone is registered (or registering) over mDNS; for tests. */
    val isAnnouncing: Boolean get() = registrationListener != null

    /** How many times registering was actually attempted (a port existed); for tests. */
    @Volatile var announceAttempts = 0
        private set

    fun startAnnouncing() {
        // No TCP listener (every port was taken): NsdManager rejects a port of 0 with an IllegalArgumentException.
        if (lanLinkProvider.tcpPort <= 0) {
            Log.w(LOG_TAG, "Not announcing via MDNS: no TCP port")
            return
        }
        if (registrationListener == null) {
            announceAttempts++
            val serviceInfo: NsdServiceInfo?
            try {
                serviceInfo = createNsdServiceInfo()
            } catch (e: IllegalAccessException) {
                Log.w(LOG_TAG, "Couldn't start announcing via MDNS: " + e.message)
                return
            }
            registrationListener = createRegistrationListener()
            try {
                mNsdManager.registerService(serviceInfo, NsdManager.PROTOCOL_DNS_SD, registrationListener)
            } catch (e: RuntimeException) { // an invalid service info or a refused registration must not end the service's start
                Log.w(LOG_TAG, "Couldn't register via MDNS: " + e.message)
                registrationListener = null
            }
        }
    }

    fun stopAnnouncing() {
        try {
            if (registrationListener != null) {
                mNsdManager.unregisterService(registrationListener)
            }
        } catch (_: IllegalArgumentException) {
            // Ignore "listener not registered" exception
        }
        registrationListener = null
    }

    fun createRegistrationListener() = object : RegistrationListener {
        override fun onServiceRegistered(serviceInfo: NsdServiceInfo) {
            // If Android changed the service name to avoid conflicts, here we can read it.
            Log.i(LOG_TAG, "Registered ${serviceInfo.serviceName}")
        }

        override fun onRegistrationFailed(serviceInfo: NsdServiceInfo?, errorCode: Int) {
            Log.e(LOG_TAG, "Registration failed with: $errorCode")
        }

        override fun onServiceUnregistered(serviceInfo: NsdServiceInfo?) {
            Log.d(LOG_TAG, "Service unregistered: $serviceInfo")
        }

        override fun onUnregistrationFailed(serviceInfo: NsdServiceInfo?, errorCode: Int) {
            Log.e(LOG_TAG, "Unregister of $serviceInfo failed with: $errorCode")
        }
    }

    @Throws(IllegalAccessException::class)
    fun createNsdServiceInfo(): NsdServiceInfo {
        val serviceInfo = NsdServiceInfo()

        val deviceId = getDeviceId(context)
        // Without resolving the DNS, the service name is the only info we have so it must be sufficient to identify a device.
        // Also, it must be unique, otherwise it will be automatically renamed. For these reasons we use the deviceId.
        serviceInfo.serviceName = deviceId
        serviceInfo.serviceType = SERVICE_TYPE
        serviceInfo.port = lanLinkProvider.tcpPort

        // The following fields aren't really used for anything, since we can't include enough info
        // for it to be useful (namely: we can't include the device certificate).
        // Each field (key + value) needs to be < 255 bytes. All the fields combined need to be < 1300 bytes.
        val deviceName = getDeviceName(context)
        val deviceType = deviceType.toString()
        val protocolVersion = DeviceHelper.PROTOCOL_VERSION.toString()
        serviceInfo.setAttribute("id", deviceId)
        serviceInfo.setAttribute("name", deviceName)
        serviceInfo.setAttribute("type", deviceType)
        serviceInfo.setAttribute("protocol", protocolVersion)

        Log.i(LOG_TAG, "My MDNS info: $serviceInfo")

        return serviceInfo
    }

    fun createDiscoveryListener() = object : DiscoveryListener {
        val myId: String = getDeviceId(context)

        override fun onDiscoveryStarted(serviceType: String?) {
            Log.i(LOG_TAG, "Service discovery started: $serviceType")
        }

        override fun onServiceFound(serviceInfo: NsdServiceInfo) {
            Log.d(LOG_TAG, "Service discovered: $serviceInfo")

            val deviceId = serviceInfo.serviceName

            if (myId == deviceId) {
                Log.d(LOG_TAG, "Discovered myself, ignoring.")
                return
            }

            if (lanLinkProvider.visibleDevices.containsKey(deviceId)) {
                Log.i(LOG_TAG, "MDNS discovered $deviceId to which I'm already connected to. Ignoring.")
                return
            }

            // We use a queue because only one service can be resolved at
            // a time, otherwise we get error 3 (already active) in onResolveFailed.
            mNsdResolveQueue.resolveOrEnqueue(serviceInfo, createResolveListener())
        }

        override fun onServiceLost(serviceInfo: NsdServiceInfo?) {
            // Benign and frequent (the emulator's mDNS drops and re-finds the desk about twice a minute): not a warning.
            Log.d(LOG_TAG, "Service lost: ${serviceInfo?.serviceName}")
            // We can't see this device via mdns. This probably means it's not reachable anymore
            // but we do nothing here since we have other ways to do detect unreachable devices
            // that hopefully will also trigger.
        }

        override fun onDiscoveryStopped(serviceType: String?) {
            Log.i(LOG_TAG, "MDNS discovery stopped: $serviceType")
        }

        override fun onStartDiscoveryFailed(serviceType: String?, errorCode: Int) {
            Log.e(LOG_TAG, "MDNS discovery start failed: $errorCode")
        }

        override fun onStopDiscoveryFailed(serviceType: String?, errorCode: Int) {
            Log.e(LOG_TAG, "MDNS discovery stop failed: $errorCode")
        }
    }

    /**
     * Returns a new listener instance since NsdManager wants a different listener each time you call resolveService
     */
    fun createResolveListener() = object : NsdManager.ResolveListener {
        override fun onResolveFailed(serviceInfo: NsdServiceInfo?, errorCode: Int) {
            Log.w(LOG_TAG, "MDNS error $errorCode resolving service: $serviceInfo")
        }

        override fun onServiceResolved(serviceInfo: NsdServiceInfo) {
            Log.i(LOG_TAG, "MDNS successfully resolved $serviceInfo")

            // Any host on the network can advertise this service: on a network the person did not trust the phone does not
            // answer it with its identity (id, name, capabilities, port). Custom hosts and the QR hint do not come through
            // here; they reach sendUdpIdentityPacket directly and are still sent.
            if (!mayAnswerService(org.desklink.mobile.helpers.TrustedNetworkHelper.isTrustedNetwork(context))) return

            // Let the LanLinkProvider handle the connection
            // Null on API 34+ when the service resolved with no address: nothing to answer.
            val remoteAddress = serviceInfo.host ?: return
            // TODO: In protocol version 8 we should be able to call "identityPacketReceived"
            //       here, since we already have all the info we need to start a connection
            //       and the remaining identity info will be exchanged later.
            lanLinkProvider.sendUdpIdentityPacket(mutableListOf<InetAddress?>(remoteAddress), null)
        }
    }

    companion object {
        /** A service some host advertises is answered with this phone's identity only on a trusted network. */
        @JvmStatic
        fun mayAnswerService(trustedNetwork: Boolean) = trustedNetwork

        const val LOG_TAG: String = "MdnsDiscovery"

        const val SERVICE_TYPE: String = DeskLinkProtocol.MDNS_SERVICE_TYPE
    }
}
