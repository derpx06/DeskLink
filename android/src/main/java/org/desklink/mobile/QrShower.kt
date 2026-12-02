/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile

import android.util.Log
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.common.BitMatrix
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.desklink.mobile.backends.lan.LanLinkProvider
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.security.SslHelper
import java.net.NetworkInterface
import java.security.MessageDigest

/** The phone's one live code, and what happens to a proof that arrives for it. */
object QrShower {
    private const val TAG = "DeskLink/QrShower"

    @Volatile private var live: QrShow? = null

    /** The code last started, kept while its proof is being approved (then [live] is already null) so a rotation redraws it. */
    @Volatile private var shown: QrShow? = null
    private val approvingState = MutableStateFlow<String?>(null)

    /** The device whose proof verified and whose person is being asked "Pair with <name>?". */
    val approving: StateFlow<String?> = approvingState.asStateFlow()

    /** Starts a code (replacing any live one) for whoever scans, or for [scannerId] only. */
    fun start(context: android.content.Context, scannerId: String? = null): QrShow {
        val fp = MessageDigest.getInstance("SHA-256").digest(SslHelper.certificate.encoded)
        return QrShow(DeviceHelper.getDeviceId(context), fp, scannerId).also { live = it; shown = it; approvingState.value = null }
    }

    fun cancel() { live = null; shown = null }

    /** The code to draw again after a rotation: the live one, or the one being approved. Null: start a new one. */
    fun resumable(): QrShow? = live() ?: shown?.takeIf { approvingState.value != null }

    fun live(): QrShow? = live?.takeIf { !it.expired(System.currentTimeMillis()) }

    /** The text to draw: the code with this phone's LAN addresses and listening port, so the scanner dials it with no discovery. */
    fun text(code: QrShow): String {
        val port = LanLinkProvider.instance?.tcpPort?.takeIf { it > 0 }
        return code.uri(if (port == null) emptyList() else ownLanAddresses(), port)
    }

    fun ownLanAddresses(): List<String> = runCatching {
        NetworkInterface.getNetworkInterfaces().toList().filter { it.isUp && !it.isLoopback }
            .flatMap { it.inetAddresses.toList() }.mapNotNull { it.hostAddress }
            .filter { QrPairing.lanIpv4(it) != null }.distinct().take(8)
    }.getOrDefault(emptyList())

    /** A `desklink.pair.qr` from [device]: the shower verifies. A valid proof asks the person (the existing consent), nothing else. */
    fun onProof(device: Device, np: NetworkPacket) {
        val code = live
        if (code == null) { Log.i(TAG, "Proof from ${device.deviceId}, but no code is showing"); return }
        val verdict = code.verify(device.deviceId, device.certificate.encoded, np.getStringOrNull("mac").orEmpty())
        Log.i(TAG, "Proof from ${device.deviceId}: $verdict")
        if (verdict == QrShow.Verdict.OK) {
            live = null
            if (device.pairingHandler.beginQrApproval(device.certificate)) approvingState.value = device.deviceId
        } else if (verdict != QrShow.Verdict.MALFORMED) {
            // The scanner's attempt fails at once instead of waiting out its timer.
            device.sendPacket(NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR).apply { this["pair"] = false })
        }
    }

    fun answered() { approvingState.value = null }

    fun matrix(text: String): BitMatrix =
        QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.M, EncodeHintType.MARGIN to 0))
}
