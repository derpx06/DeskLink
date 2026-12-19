package org.desklink.mobile.plugins

import android.content.Context
import io.mockk.every
import io.mockk.just
import io.mockk.mockk
import io.mockk.mockkObject
import io.mockk.mockkStatic
import io.mockk.runs
import io.mockk.unmockkAll
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.lockdevice.LockDevicePlugin
import org.desklink.mobile.plugins.mousereceiver.AccessibilityGate
import org.desklink.mobile.plugins.mousereceiver.MouseReceiverService
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Android 9 and newer: a lock that did not happen says the accessibility service is why; one that did, says nothing more. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LockDeviceReasonRobolectricTest {
    @After fun tearDown() = unmockkAll()

    private fun answerTo(locked: Boolean): NetworkPacket? {
        mockkStatic(MouseReceiverService::class)
        every { MouseReceiverService.powerButton() } returns locked
        mockkObject(AccessibilityGate)
        every { AccessibilityGate.acquire(any(), any()) } returns null
        every { AccessibilityGate.sessionEnded(any()) } just runs
        val sent = mutableListOf<NetworkPacket>()
        val device = mockk<Device>(relaxed = true) {
            every { deviceId } returns "desk"
            every { sendPacket(capture(sent)) } returns Unit
        }
        val context = mockk<Context>(relaxed = true) {
            every { getSystemService(android.app.KeyguardManager::class.java) } returns mockk(relaxed = true)
        }
        val plugin = LockDevicePlugin().apply { setContext(context, device) }
        plugin.onPacketReceived(NetworkPacket("desklink.lock.request").apply { set("setLocked", true) })
        verify(exactly = 1) { MouseReceiverService.powerButton() }
        return sent.firstOrNull { it.has("lockResult") }
    }

    @Test
    fun aLockTheServiceCouldNotDoSaysAccessibility() {
        val answer = answerTo(locked = false)!!
        assert(!answer.getBoolean("lockResult"))
        assert(answer.getString("lockFailed") == "accessibility") { answer.serialize() }
    }

    @Test
    fun aLockThatHappenedCarriesNoReason() {
        val answer = answerTo(locked = true)!!
        assert(answer.getBoolean("lockResult"))
        assert(!answer.has("lockFailed")) { answer.serialize() }
    }
}
