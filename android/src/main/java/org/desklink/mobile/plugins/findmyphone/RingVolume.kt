/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import android.content.Context
import android.media.AudioManager
import androidx.core.content.edit

/**
 * The alarm volume to put back after "find my phone" ring: remembered on disk while it rings, so a process that dies mid-ring
 * (killed, crashed) does not leave the phone's alarm at full volume for good. Restored at the next app start.
 */
object RingVolume {
    private const val PREFS = "findmyphone_ring"
    private const val KEY = "previous_alarm_volume"

    /** A ring lasts at most this long unless the person stops it first. */
    const val RING_LIMIT_MS = 60_000L

    @JvmStatic
    fun remember(context: Context, volume: Int) =
        // commit, not apply: the whole point is that a ring that dies right after still finds its volume waiting.
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit(commit = true) { putInt(KEY, volume) }

    @JvmStatic
    fun forget(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit(commit = true) { remove(KEY) }

    /** The volume a dead ring left to restore, or null. */
    fun pending(context: Context): Int? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).takeIf { it.contains(KEY) }?.getInt(KEY, -1)?.takeIf { it >= 0 }

    /** At app start: puts a left-over alarm volume back. */
    fun restoreIfLeft(context: Context, audio: AudioManager? = context.getSystemService(AudioManager::class.java)) {
        val volume = pending(context) ?: return
        runCatching { audio?.setStreamVolume(AudioManager.STREAM_ALARM, volume, 0) }
        forget(context)
    }

    private var rings = 0
    private var original = -1

    /**
     * One ring wants the alarm loud. The volume to put back is the one before the FIRST ring (two desks can ring at once: the
     * second must not take the already-raised level as the original); the last [release] restores it.
     */
    @JvmStatic
    @Synchronized
    fun acquire(context: Context, audio: AudioManager) {
        if (rings++ == 0) {
            original = audio.getStreamVolume(AudioManager.STREAM_ALARM)
            remember(context, original)
            audio.setStreamVolume(AudioManager.STREAM_ALARM, audio.getStreamMaxVolume(AudioManager.STREAM_ALARM), 0)
        }
    }

    @JvmStatic
    @Synchronized
    fun release(context: Context, audio: AudioManager) {
        if (rings == 0 || --rings > 0) return
        audio.setStreamVolume(AudioManager.STREAM_ALARM, original, 0)
        original = -1
        forget(context)
    }
}
