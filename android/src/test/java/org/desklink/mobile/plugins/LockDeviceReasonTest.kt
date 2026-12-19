package org.desklink.mobile.plugins

import android.content.Context
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkStatic
import io.mockk.unmockkAll
import io.mockk.verify
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.lockdevice.LockDevicePlugin
import org.desklink.mobile.plugins.mousereceiver.MouseReceiverService
import org.junit.After
import org.junit.Test

/**
 * The desk's Lock always gets an answer that says why a lock did not happen (`lockFailed`), so it can tell
 * the person the real reason. Plain JVM: `Build.VERSION.SDK_INT` is 0 here, which is "below Android 9".
 */
class LockDeviceReasonTest {
    @After fun tearDown() = unmockkAll()

    private fun lockRequest() = NetworkPacket("desklink.lock.request").apply { set("setLocked", true) }

    @Test
    fun belowAndroid9TheLockIsAnsweredUnsupportedWithoutTryingIt() {
        mockkStatic(MouseReceiverService::class)
        every { MouseReceiverService.powerButton() } returns true
        val device = mockk<Device>(relaxed = true) { every { deviceId } returns "desk" }
        val context = mockk<Context>(relaxed = true) {
            every { getSystemService(android.app.KeyguardManager::class.java) } returns mockk(relaxed = true)
        }
        val plugin = LockDevicePlugin().apply { setContext(context, device) }

        plugin.onPacketReceived(lockRequest())

        verify(exactly = 0) { MouseReceiverService.powerButton() }
        verify(exactly = 1) {
            device.sendPacket(match { it.type == "desklink.lock" && it.has("lockResult") && !it.getBoolean("lockResult") && it.getString("lockFailed") == "unsupported" })
        }
    }
}
