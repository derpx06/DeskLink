/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import android.preference.PreferenceManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import java.io.File
import java.util.concurrent.ScheduledFuture
import org.desklink.mobile.Device
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.session.PairingState
import org.desklink.mobile.session.SessionBinding
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * An attempt started while a rung was still pending (the desk redialled, or asked for a restart) failed without a retry: the
 * rung's claim was still held, and the attempt's timers were cancelled before that was noticed. It sat dead for up to 30 s.
 */
@RunWith(RobolectricTestRunner::class)
class RecoveryClaimTest {
    private val cls = WebRtcSessionCoordinator::class.java
    private fun field(name: String) = cls.getDeclaredField(name).apply { isAccessible = true }
    private val source = File("src/main/java/org/desklink/mobile/webrtc/WebRtcSessionCoordinator.kt").readText()

    private fun setup(): Pair<WebRtcSessionCoordinator, SessionBinding> {
        val app = ApplicationProvider.getApplicationContext<Application>()
        PreferenceManager.getDefaultSharedPreferences(app).edit().putString("device_id_preference", "0000-phone").commit()
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "zzzz-desk"
        val sessions = DeviceManager()
        val binding = sessions.register("zzzz-desk", mockk<SessionTransport>(relaxed = true), PairingState.PAIRED).binding
        return WebRtcSessionCoordinator(app, device, sessions, terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> }) to binding
    }

    @Test
    fun `an attempt that starts takes over the pending rung's claim`() {
        val (coordinator, binding) = setup()
        val recovery = field("recovery").get(coordinator) as WebRtcRecoveryPolicy
        assertNotNull(recovery.claimDelayMillis())
        // Closed, so the start stops before it needs the native library.
        field("closed").setBoolean(coordinator, true)
        runCatching {
            cls.getDeclaredMethod("startInitiatorLocked", SessionBinding::class.java, List::class.java).apply { isAccessible = true }
                .invoke(coordinator, binding, emptyList<Any>())
        }
        assertNotNull("this attempt's failure can be retried", recovery.claimDelayMillis())
    }

    @Test
    fun `a failure that schedules nothing leaves the attempt its timers`() {
        val (coordinator, binding) = setup()
        val watchdog = mockk<ScheduledFuture<*>>(relaxed = true)
        synchronized(field("lock").get(coordinator)!!) {
            field("activeAttemptId").set(coordinator, "attempt-1")
            field("activeBinding").set(coordinator, binding)
            field("offerWatchdog").set(coordinator, watchdog)
        }
        (field("recovery").get(coordinator) as WebRtcRecoveryPolicy).claimDelayMillis()
        cls.getDeclaredMethod("scheduleRecovery", SessionBinding::class.java, String::class.java, String::class.java, Boolean::class.javaPrimitiveType)
            .apply { isAccessible = true }
            .invoke(coordinator, binding, "attempt-1", "ICE failed", false)
        verify(exactly = 0) { watchdog.cancel(any()) }
    }

    /** Both need a native peer to run: pinned by source. */
    @Test
    fun `an answering attempt has an age and an offer is watched before it is made`() {
        val offer = source.substringAfter("SignalingMessageType.OFFER -> {\n                require(").substringBefore("SignalingMessageType.ANSWER -> {")
        assertTrue(offer.contains("attemptStartedAt = SystemClock.elapsedRealtime()"))
        val start = source.substringAfter("private fun startInitiatorLocked(").substringBefore("\n    }\n")
        assertTrue(start.indexOf("armOfferWatchdogLocked(") in 0 until start.indexOf("createOffer()"))
    }
}
