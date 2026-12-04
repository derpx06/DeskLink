/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile

import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

/**
 * A pairing code this device SHOWS (docs/ANY-TO-ANY.md 5.1), the mirror of the desktop's `pairing_qr.rs`: the shower holds the
 * secret and verifies the scanner's proof ([QrPairing.proofBytes], label `desklink-qr-v1`); it expires after 5 minutes, is spent
 * by the first valid proof and is burned by wrong ones (3 per scanning device, 30 in all). A code naming a scanner refuses any
 * other device without counting it as a wrong proof. Pure: the clock is a parameter.
 */
class QrShow(
    val showerId: String,
    private val showerFp: ByteArray,
    val scannerId: String? = null,
    val secret: ByteArray = ByteArray(32).also(SecureRandom()::nextBytes),
    private val createdMs: Long = System.currentTimeMillis(),
) {
    enum class Verdict { OK, EXPIRED, NO_CODE, OTHER_DEVICE, WRONG, TOO_MANY, MALFORMED }

    private var spent = false
    private var total = 0
    private val failures = HashMap<String, Int>()

    fun expired(nowMs: Long) = nowMs - createdMs >= LIFETIME_MS

    /** `desklink://pair?v=2&showerId=..[&scannerId=..]&fp=..&s=..[&a=..&p=..]` */
    fun uri(addresses: List<String> = emptyList(), port: Int? = null): String = buildString {
        append("desklink://pair?v=2&showerId=").append(showerId)
        scannerId?.let { append("&scannerId=").append(it) }
        append("&fp=").append(b64(showerFp)).append("&s=").append(b64(secret))
        if (addresses.isNotEmpty() && port != null) append("&a=").append(addresses.joinToString(",")).append("&p=").append(port)
    }

    /** Checks a proof from the device whose link presented [scannerCertDer]; success spends the code. */
    @Synchronized
    fun verify(scannerId: String, scannerCertDer: ByteArray, macB64: String, nowMs: Long = System.currentTimeMillis()): Verdict {
        val received = runCatching { Base64.getUrlDecoder().decode(macB64.trimEnd('=')) }.getOrNull() ?: return Verdict.MALFORMED
        if (spent) return Verdict.NO_CODE
        if (expired(nowMs)) { spent = true; return Verdict.EXPIRED }
        val scannerFp = MessageDigest.getInstance("SHA-256").digest(scannerCertDer)
        val key = scannerFp.joinToString("") { "%02x".format(it) }
        if ((failures[key] ?: 0) >= MAX_FAILURES) return Verdict.TOO_MANY
        if (this.scannerId != null && this.scannerId != scannerId) return Verdict.OTHER_DEVICE
        val expected = QrPairing.proofBytes(secret, showerId, scannerId, showerFp, scannerFp)
        if (MessageDigest.isEqual(received, expected)) { spent = true; return Verdict.OK }
        failures[key] = (failures[key] ?: 0) + 1
        if (++total >= MAX_TOTAL_FAILURES) spent = true
        return Verdict.WRONG
    }

    private fun b64(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    companion object {
        const val LIFETIME_MS = 300_000L
        const val MAX_FAILURES = 3
        const val MAX_TOTAL_FAILURES = 30
    }
}
