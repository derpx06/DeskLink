/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.introduce

import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.PairingHandler
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.security.RsaHelper
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.WebRtcFeatureProfile

/**
 * The phone's runtime around [IntroductionBook]: what arrives, what the person is asked, and the one thing a yes does (the lower
 * device id sends the ordinary pair request when a link to that very certificate is up).
 */
object Introductions {
    private const val TAG = "DeskLink/Introduce"

    @Volatile private var book: IntroductionBook? = null
    private val offersState = MutableStateFlow<List<Offer>>(emptyList())

    /** Offers waiting for "Connect to <name>?". */
    val offers: StateFlow<List<Offer>> = offersState.asStateFlow()

    private fun book(): IntroductionBook = book ?: synchronized(this) {
        book ?: IntroductionBook(DeviceHelper.getDeviceId(DeskLinkApplication.getInstance())).also { book = it }
    }

    /** Tests and unpair. */
    internal fun reset(b: IntroductionBook?) { book = b; offersState.value = emptyList() }

    private fun fingerprintOf(device: Device) = Introduce.fingerprintHex(device.certificate.encoded)

    /** A `desklink.introduce` from [device] (a report: it changes nothing but the waiting offers). */
    fun onPacket(device: Device, np: NetworkPacket): Boolean {
        val body = listOf("to", "name", "fingerprint", "nonce", "sig").associateWith { np.getStringOrNull(it).orEmpty() }
        val key = if (device.isPaired) runCatching { device.certificate.publicKey }.getOrNull() else null
        val app = DeskLinkApplication.getInstance()
        val result = book().receive(device.deviceId, key, body) { app.getDevice(it)?.isPaired == true }
        if (result is IntroductionBook.Result.Refused) Log.i(TAG, "Refused an introduction from ${device.deviceId}: ${result.why}")
        offersState.value = book().offers()
        // Nobody looks at the phone: the question must not lapse unseen (120 s) with the app closed.
        if (result is IntroductionBook.Result.Accepted && !org.desklink.mobile.ui.MainActivity.shown) {
            offersState.value.lastOrNull()?.let { runCatching { notifyOffer(app, device.name, it) } }
        }
        return result is IntroductionBook.Result.Accepted
    }

    private const val NOTIFICATION_ID = 1743

    /** A heads-up that opens the app, where the Connect / Decline question is (what a yes does is decided there, never from a notification button). */
    private fun notifyOffer(context: android.content.Context, introducer: String, offer: Offer) {
        val manager = androidx.core.app.NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        if (android.os.Build.VERSION.SDK_INT >= 33 &&
            androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED
        ) return
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        val tap = android.app.PendingIntent.getActivity(context, NOTIFICATION_ID, open, android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE)
        manager.notify(
            NOTIFICATION_ID,
            androidx.core.app.NotificationCompat.Builder(context, org.desklink.mobile.helpers.NotificationHelper.Channels.REQUESTS)
                .setSmallIcon(org.desklink.mobile.R.drawable.ic_notification)
                .setContentTitle(context.getString(org.desklink.mobile.R.string.introduce_title, offer.name))
                .setContentText(context.getString(org.desklink.mobile.R.string.introduce_body, introducer, offer.name))
                .setContentIntent(tap)
                .setPriority(androidx.core.app.NotificationCompat.PRIORITY_HIGH)
                .setAutoCancel(true)
                .setTimeoutAfter(120_000)
                .build(),
        )
    }

    /** Drops offers that waited too long (the dialog goes). */
    fun refresh() {
        offersState.value = book().offers()
        if (offersState.value.isEmpty()) cancelNotice()
    }

    private fun cancelNotice() {
        runCatching { androidx.core.app.NotificationManagerCompat.from(DeskLinkApplication.getInstance()).cancel(NOTIFICATION_ID) }
    }

    /** The person answered "Connect to <name>?". */
    fun answer(offer: Offer, accept: Boolean) {
        book().answer(offer, accept)
        offersState.value = book().offers()
        if (offersState.value.isEmpty()) cancelNotice()
        if (accept) DeskLinkApplication.getInstance().getDevice(offer.to)?.let(::onLink)
    }

    /** Whether [a] and [b] can be offered to each other here: both paired, not paired with each other, both take the packet. */
    fun canOffer(a: Device, b: Device): Boolean = a.deviceId != b.deviceId && a.isPaired && b.isPaired &&
        a.hasActiveWebRtcFeatureTransport && b.hasActiveWebRtcFeatureTransport &&
        WebRtcFeatureProfile.peerAccepts(a.deviceId, DeskLinkProtocol.PACKET_TYPE_INTRODUCE) &&
        WebRtcFeatureProfile.peerAccepts(b.deviceId, DeskLinkProtocol.PACKET_TYPE_INTRODUCE)

    /** "Offer to connect A and B": one signed packet to each, naming the other. False when [canOffer] says no. */
    fun offer(a: Device, b: Device): Boolean {
        if (!canOffer(a, b)) return false
        val context = DeskLinkApplication.getInstance()
        val me = DeviceHelper.getDeviceId(context)
        val key = RsaHelper.getPrivateKey(context)
        val now = System.currentTimeMillis()
        for ((recipient, other) in listOf(a to b, b to a)) {
            val fields = Introduce.body(key, me, recipient.deviceId, other.deviceId, other.name, fingerprintOf(other), now)
            val np = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_INTRODUCE)
            fields.forEach { (k, v) -> np[k] = v }
            recipient.sendPacket(np)
        }
        return true
    }

    /**
     * A link to [device] is up. With a yes standing for exactly this certificate, the lower id sends the ordinary pair request
     * (again after 35 s if unanswered); with any other certificate the yes is dropped and nothing is paired.
     */
    fun onLink(device: Device) {
        if (device.isPaired || !book().hasYes(device.deviceId)) return
        if (!book().yesFor(device.deviceId, fingerprintOf(device))) return
        if (!book().initiates(device.deviceId)) return
        if (device.pairStatus == PairingHandler.PairState.NotPaired) device.requestPairing()
        retryExecutor.schedule({
            runCatching {
                if (!device.isPaired && book().yesFor(device.deviceId, fingerprintOf(device)) && device.pairStatus != PairingHandler.PairState.RequestedByPeer) {
                    device.pairingHandler.cancelPairing() // an unanswered request is ended before it is asked again
                    device.requestPairing()
                }
            }
        }, Introduce.RETRY_PAIR_MS, java.util.concurrent.TimeUnit.MILLISECONDS)
    }

    /** An incoming pair request from [device]: accepted without a key only when our own yes stands for the certificate on its link. */
    fun autoAccept(device: Device): Boolean {
        if (!vouchedFor(device)) return false
        book().clearYes(device.deviceId)
        return true
    }

    /** Whether our own yes stands for exactly the certificate on [device]'s link: there is no code to compare then. */
    fun vouchedFor(device: Device): Boolean = book().hasYes(device.deviceId) && book().yesFor(device.deviceId, fingerprintOf(device))

    private val retryExecutor = java.util.concurrent.Executors.newSingleThreadScheduledExecutor { r -> Thread(r, "desklink-introduce").apply { isDaemon = true } }
}
