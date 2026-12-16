/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import android.app.Application
import android.media.AudioManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.mockk
import io.mockk.verify
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class RingVolumeTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    // Storage of its own: the app's start restores a left-over volume on a background thread, which on a slow machine
    // consumed the value a test had just saved.
    private val own = object : android.content.ContextWrapper(app) {
        override fun getSharedPreferences(name: String, mode: Int) = app.getSharedPreferences("test_$name", mode)
    }

    @Test
    fun aVolumeLeftByARingThatDiedIsPutBackAtTheNextStart() {
        RingVolume.remember(own, 3)
        assertEquals(3, RingVolume.pending(own))
        val audio = mockk<AudioManager>(relaxed = true)
        RingVolume.restoreIfLeft(own, audio)
        verify { audio.setStreamVolume(AudioManager.STREAM_ALARM, 3, 0) }
        assertNull("only once", RingVolume.pending(own))
    }

    @Test
    fun aRingThatEndedNormallyLeavesNothingToRestore() {
        RingVolume.remember(own, 5)
        RingVolume.forget(own)
        val audio = mockk<AudioManager>(relaxed = true)
        RingVolume.restoreIfLeft(own, audio)
        verify(exactly = 0) { audio.setStreamVolume(any(), any(), any()) }
    }

    @Test
    fun aRingEndsByItselfAfterAMinute() {
        assertEquals(60_000L, RingVolume.RING_LIMIT_MS)
        assertTrue(RingVolume.RING_LIMIT_MS <= 5 * 60_000L)
    }

    @Test
    fun twoRingsRestoreTheVolumeBeforeTheFirstOnlyWhenTheLastStops() {
        var volume = 4
        val audio = mockk<AudioManager>(relaxed = true)
        io.mockk.every { audio.getStreamVolume(AudioManager.STREAM_ALARM) } answers { volume }
        io.mockk.every { audio.getStreamMaxVolume(AudioManager.STREAM_ALARM) } returns 7
        io.mockk.every { audio.setStreamVolume(AudioManager.STREAM_ALARM, any(), 0) } answers { volume = secondArg() }
        RingVolume.acquire(app, audio)
        RingVolume.acquire(app, audio)
        assertEquals(7, volume)
        RingVolume.release(app, audio)
        assertEquals("one desk still rings", 7, volume)
        RingVolume.release(app, audio)
        assertEquals(4, volume)
        assertNull(RingVolume.pending(app))
    }
}
