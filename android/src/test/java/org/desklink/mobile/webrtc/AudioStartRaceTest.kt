/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.Device
import org.desklink.mobile.plugins.audio.AudioSessions
import org.desklink.mobile.plugins.audio.PhoneAudio
import org.desklink.mobile.session.DeviceManager
import org.desklink.mobile.webrtc.terminal.TerminalClient
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * The microphone service starts (no projection) after the desk has replaced its request with one for the phone's sound: a
 * refusal the service answers, never an exception out of onStartCommand that kills the app.
 */
@RunWith(RobolectricTestRunner::class)
class AudioStartRaceTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun aMicrophoneStartForASessionNowAskingForPhoneSoundIsRefusedNotThrown() {
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns "desk-audio-race"
        val coordinator = WebRtcSessionCoordinator(app, device, DeviceManager(), terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        PhoneAudio.sendingTo = null
        val sessions = WebRtcSessionCoordinator::class.java.getDeclaredField("audioSessions").apply { isAccessible = true }.get(coordinator) as AudioSessions
        sessions.open(AudioSessions.Session("r2", "phone-to-desk", "system"))
        assertFalse(coordinator.startAudioSending(null))
    }

    private fun coordinator(id: String): Pair<WebRtcSessionCoordinator, AudioSessions> {
        val device = mockk<Device>(relaxed = true)
        every { device.deviceId } returns id
        every { device.deviceType } returns org.desklink.mobile.DeviceType.LAPTOP
        val c = WebRtcSessionCoordinator(app, device, DeviceManager(), terminal = mockk<TerminalClient>(relaxed = true), onStateChanged = { _, _ -> })
        return c to (WebRtcSessionCoordinator::class.java.getDeclaredField("audioSessions").apply { isAccessible = true }.get(c) as AudioSessions)
    }

    private fun WebRtcSessionCoordinator.hears(kind: WebRtcRemoteSessionControlKind, id: String, why: String? = null) {
        val attempt = "a".repeat(32)
        val message = WebRtcRemoteSessionController(neutralPeer = { false }) { "desk" }
            .makeMessage(kind, attempt, WebRtcWireBinding("desk", "phone", 1, 1), remoteSessionId = id).copy(reason = why, audioDirection = "desk-to-phone")
        javaClass.getDeclaredMethod("handleAudioMessageLocked", WebRtcRemoteSessionControlMessage::class.java).apply { isAccessible = true }.invoke(this, message)
    }

    /** The computer's sound broke there: the switch here does not go on saying "on" over silence. */
    @Test
    fun soundThatBrokeAtTheComputerTurnsTheSwitchOff() {
        val (c, sessions) = coordinator("desk-broke")
        PhoneAudio.setPlayDeskSound(app, "desk-broke", true)
        sessions.open(AudioSessions.Session("s1", "desk-to-phone", "system", live = true))
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_STOP, "s1", "screen-share-ended")
        org.junit.Assert.assertTrue("only the picture ended", PhoneAudio.playDeskSound(app, "desk-broke"))
        sessions.open(AudioSessions.Session("s2", "desk-to-phone", "system", live = true))
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_STOP, "s2", "unavailable")
        assertFalse(PhoneAudio.playDeskSound(app, "desk-broke"))
    }

    /** Off right after on: the computer's "it plays now" for the sound just ended is not new sound. */
    @Test
    fun aLateReadyForAnEndedSoundIsIgnored() {
        val (c, sessions) = coordinator("desk-late")
        sessions.open(AudioSessions.Session("s3", "desk-to-phone", "system"))
        c.stopDeskSound()
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_READY, "s3")
        org.junit.Assert.assertNull(sessions.hearing)
    }

    /** "No answer" was said and the switch went back: the answer that comes after it plays nothing. */
    @Test
    fun anAnswerAfterNoAnswerWasToldPlaysNothing() {
        val (c, sessions) = coordinator("desk-slow")
        sessions.open(AudioSessions.Session("s4", "desk-to-phone", "system"))
        c.javaClass.getDeclaredMethod("noAnswer", String::class.java).apply { isAccessible = true }.invoke(c, "s4")
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_READY, "s4")
        org.junit.Assert.assertNull(sessions.hearing)
    }

    /** A computer's screen offers its sound at the moment this phone asks for it: one of them plays, not neither. */
    @Test
    fun anOfferThatCrossesOurAskLeavesTheAskToBeAnswered() {
        val (c, sessions) = coordinator("desk-cross")
        sessions.open(AudioSessions.Session("asked", "desk-to-phone", "system"))
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_READY, "offered")
        org.junit.Assert.assertEquals("asked", sessions.hearing?.remoteSessionId)
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_READY, "asked")
        org.junit.Assert.assertTrue(sessions.hearing!!.live)
        // With nothing asked for, the offer is taken.
        sessions.end("asked")
        c.hears(WebRtcRemoteSessionControlKind.AUDIO_READY, "offered-2")
        org.junit.Assert.assertEquals("offered-2", sessions.hearing?.remoteSessionId)
    }
}
