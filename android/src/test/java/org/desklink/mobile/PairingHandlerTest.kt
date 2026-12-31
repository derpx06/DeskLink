/*
 * SPDX-FileCopyrightText: 2025 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile

import org.junit.Assert
import org.junit.Test
import org.desklink.mobile.helpers.security.SslHelper

class PairingHandlerTest {
    private fun nonce(value: Byte) = ByteArray(32) { value }

    /** Same vectors as pairing.rs. */
    @Test
    fun theCodeAndTheCommitmentMatchTheDesktops() {
        val (a, b) = "aaa".toByteArray() to "bbb".toByteArray()
        Assert.assertEquals("112148", PairingHandler.verificationCode(a, b, nonce(1), nonce(2), 42))
        Assert.assertEquals("112148", PairingHandler.verificationCode(b, a, nonce(1), nonce(2), 42))
        Assert.assertNotEquals("112148", PairingHandler.verificationCode(a, b, nonce(2), nonce(1), 42))
        Assert.assertEquals("9df17fc4c43757d6ccbe6790f4611e8b5c855aff9f72e36a7911c909192bf39c", PairingHandler.commitment(nonce(1)))
    }

    @Test
    fun onlySoManyRequestsAreAnsweredInAMinute() {
        PairingHandler.forgetAnswered()
        repeat(10) { Assert.assertTrue(PairingHandler.answeringAllowed(1_000)) }
        Assert.assertFalse(PairingHandler.answeringAllowed(30_000))
        Assert.assertTrue(PairingHandler.answeringAllowed(61_001))
        PairingHandler.forgetAnswered()
    }

}

/** Clock skew and crossing requests, against a handler with a mocked device. */
@org.junit.runner.RunWith(org.robolectric.RobolectricTestRunner::class)
class PairingHandlerClockTest {
    private val app = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.app.Application>()

    private class Recorder : PairingHandler.PairingCallback {
        val failures = mutableListOf<String>()
        var prompts = 0
        var paired = 0
        override fun incomingPairRequest() { prompts++ }
        override fun pairingSuccessful() { paired++ }
        override fun pairingFailed(error: String) { failures += error }
        override fun unpaired(device: Device) = Unit
    }

    private val theirs = ByteArray(32) { 7 }
    private val sent = mutableListOf<NetworkPacket>()

    private fun pair(key: String? = null, value: String = "") = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR).apply {
        this["pair"] = true
        if (key != null) this[key] = value
    }
    private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }

    private fun request(secondsFromNow: Long) = NetworkPacket(NetworkPacket.PACKET_TYPE_PAIR).apply {
        this["pair"] = true
        this["timestamp"] = System.currentTimeMillis() / 1000L + secondsFromNow
        this["commit"] = PairingHandler.commitment(theirs)
    }

    private fun handler(state: PairingHandler.PairState, recorder: Recorder, otherId: String): PairingHandler {
        org.desklink.mobile.helpers.DeviceHelper.initializeDeviceId(app)
        val device = io.mockk.mockk<Device>(relaxed = true)
        io.mockk.every { device.context } returns app
        io.mockk.every { device.deviceId } returns otherId
        io.mockk.every { device.protocolVersion } returns 9
        io.mockk.every { device.isReachable } returns true
        io.mockk.every { device.hasBootstrapLink } returns true
        val certificate = io.mockk.mockk<java.security.cert.Certificate>(relaxed = true)
        io.mockk.every { certificate.publicKey.encoded } returns byteArrayOf(1, 2, 3)
        io.mockk.every { device.certificate } returns certificate
        org.desklink.mobile.helpers.security.SslHelper.certificate = certificate
        io.mockk.every { device.sendPacket(capture(sent)) } returns Unit
        io.mockk.every { device.sendPacket(capture(sent), any()) } answers { secondArg<Device.SendPacketStatusCallback>().onSuccess() }
        PairingHandler.forgetAnswered()
        return PairingHandler(device, recorder, state)
    }

    @Test
    fun aRequestFromASkewedClockSaysSoAndNeverPrompts() {
        for (skew in listOf(-7_200L, 7_200L, -86_400L)) {
            val recorder = Recorder()
            val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
            handler.packetReceived(request(skew))
            Assert.assertEquals(PairingHandler.PairState.NotPaired, handler.state)
            Assert.assertEquals(0, recorder.prompts)
            Assert.assertEquals(listOf(app.getString(R.string.error_clocks_not_match)), recorder.failures)
        }
        val recorder = Recorder()
        val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
        handler.packetReceived(request(-120))
        Assert.assertEquals(PairingHandler.PairState.RequestedByPeer, handler.state)
        Assert.assertEquals("nothing to compare yet", 0, recorder.prompts)
        handler.packetReceived(pair("reveal", hex(theirs)))
        Assert.assertEquals(1, recorder.prompts)
    }

    /** An acceptance alone pairs nothing: anyone between the devices can send one. */
    @Test
    fun theAskerIsPairedOnlyWithACodeItsPersonConfirmed() {
        for (confirmFirst in listOf(true, false)) {
            val recorder = Recorder()
            val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
            handler.requestPairing()
            Assert.assertNull(handler.verificationKey())
            handler.confirmPairing()
            Assert.assertFalse("there is no code yet", handler.confirmed)
            handler.packetReceived(pair("nonce", hex(theirs)))
            Assert.assertEquals(6, handler.verificationKey()?.length)
            Assert.assertEquals(sent.first { it.has("commit") }.getString("commit"), PairingHandler.commitment(
                sent.last().getString("reveal").chunked(2).map { it.toInt(16).toByte() }.toByteArray()))
            if (confirmFirst) handler.confirmPairing() else handler.packetReceived(pair())
            Assert.assertEquals(PairingHandler.PairState.Requested, handler.state)
            Assert.assertEquals(0, recorder.paired)
            if (confirmFirst) handler.packetReceived(pair()) else handler.confirmPairing()
            Assert.assertEquals(PairingHandler.PairState.Paired, handler.state)
            Assert.assertEquals(1, recorder.paired)
            sent.clear()
        }
    }

    @Test
    fun anAcceptanceWithoutACodeIsRefusedInWords() {
        val recorder = Recorder()
        val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
        handler.requestPairing()
        handler.packetReceived(pair())
        Assert.assertEquals(PairingHandler.PairState.NotPaired, handler.state)
        Assert.assertEquals(listOf(app.getString(R.string.error_no_safe_code)), recorder.failures)
        Assert.assertFalse(sent.last().getBoolean("pair"))
    }

    @Test
    fun aRequestWhoseNumberIsNotTheCommittedOneNeverPrompts() {
        val recorder = Recorder()
        val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
        handler.packetReceived(request(0))
        handler.acceptPairing()
        Assert.assertEquals("nothing was compared", PairingHandler.PairState.RequestedByPeer, handler.state)
        handler.packetReceived(pair("reveal", hex(ByteArray(32) { 8 })))
        Assert.assertEquals(PairingHandler.PairState.NotPaired, handler.state)
        Assert.assertEquals(0, recorder.prompts)
        Assert.assertEquals(0, recorder.paired)
    }

    /** Pair tapped for a device that is asking shows its question again; only the answer to the code pairs. */
    @Test
    fun askingBackDoesNotAcceptTheOthersRequest() {
        val recorder = Recorder()
        val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
        handler.packetReceived(request(0))
        Assert.assertFalse(handler.answerable)
        handler.packetReceived(pair("reveal", hex(theirs)))
        Assert.assertTrue(handler.answerable)
        handler.requestPairing()
        Assert.assertEquals(PairingHandler.PairState.RequestedByPeer, handler.state)
        Assert.assertEquals(2, recorder.prompts)
        Assert.assertEquals(0, recorder.paired)
        Assert.assertNotNull("it still runs out", timerJob(handler))
    }

    /** A scanned code is answered with a yes: there are no digits. */
    @Test
    fun aScannedCodeCanBeAnswered() {
        val recorder = Recorder()
        val handler = handler(PairingHandler.PairState.NotPaired, recorder, "0")
        Assert.assertTrue(handler.beginQrApproval(io.mockk.mockk(relaxed = true)))
        Assert.assertNull(handler.verificationKey())
        Assert.assertTrue(handler.answerable)
        Assert.assertEquals(1, recorder.prompts)
    }

    private fun timerJob(handler: PairingHandler): kotlinx.coroutines.Job? {
        val field = PairingHandler::class.java.getDeclaredField("pairingJob").apply { isAccessible = true }
        return (field.get(handler) as kotlinx.coroutines.Job).children.firstOrNull()
    }

    /**
     * The follower of two crossing requests adopts the leader's only if its stamp is plausible, as the desktop does, and an
     * implausible one leaves the timer of its own request exactly as it was (the same job, not re-armed).
     */
    @Test
    fun aCrossingRequestWithAnImplausibleStampIsNotAdoptedAndDoesNotRestartTheTimer() {
        // A device id that sorts below any hex id makes this device the follower.
        val recorder = Recorder()
        val handler = handler(PairingHandler.PairState.NotPaired, recorder, "")
        handler.requestPairing()
        Assert.assertEquals(PairingHandler.PairState.Requested, handler.state)
        val timer = timerJob(handler)
        Assert.assertNotNull("requesting arms the timer", timer)

        handler.packetReceived(request(-7_200))
        Assert.assertEquals(PairingHandler.PairState.Requested, handler.state)
        Assert.assertEquals(0, recorder.prompts)
        Assert.assertSame("the timer was not touched", timer, timerJob(handler))

        handler.packetReceived(request(-5))
        Assert.assertEquals(PairingHandler.PairState.RequestedByPeer, handler.state)
        Assert.assertEquals("nothing to compare yet", 0, recorder.prompts)
        handler.packetReceived(pair("reveal", hex(theirs)))
        Assert.assertEquals(1, recorder.prompts)
        handler.cancelPairing()
    }

    /** The window is the signaling's five minutes, on both sides. */
    @Test
    fun theStampWindowIsFiveMinutes() {
        val handler = handler(PairingHandler.PairState.NotPaired, Recorder(), "0")
        val now = System.currentTimeMillis() / 1000L
        Assert.assertTrue(handler.timestampIsPlausible(now - 240))
        Assert.assertTrue(handler.timestampIsPlausible(now + 240))
        Assert.assertFalse(handler.timestampIsPlausible(now - 360))
        Assert.assertFalse(handler.timestampIsPlausible(now + 360))
    }
}

@org.junit.runner.RunWith(org.robolectric.RobolectricTestRunner::class)
class PairingUserCancelTest {
    private val app = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.app.Application>()

    @org.junit.Test fun yourOwnCancelIsNotShownAsAFailure() {
        org.junit.Assert.assertTrue(PairingHandler.isUserCancel(app, app.getString(R.string.error_canceled_by_user)))
        org.junit.Assert.assertFalse(PairingHandler.isUserCancel(app, app.getString(R.string.error_canceled_by_other_peer)))
        org.junit.Assert.assertFalse(PairingHandler.isUserCancel(app, app.getString(R.string.error_not_reachable)))
    }
}
