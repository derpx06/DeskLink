/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.findmyphone

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.media.VolumeProvider
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.content.ContextCompat

/**
 * The phone's own buttons end a ring, as they silence a call: whoever holds the phone need not unlock it (or know its password).
 * The screen is lit when the ring starts, so Stop is there on the lock screen and one press of the power button turns it off, which
 * ends the ring. A volume button ends it with the screen on or off: a playing media session with its own volume gets those keys
 * wherever the person is. Made for one ring at a time per computer; [start] and [stop] may be called again.
 */
class RingButtons(private val context: Context, private val onPressed: Runnable) {
    private val main = Handler(Looper.getMainLooper())
    private var session: MediaSession? = null
    private var screen: PowerManager.WakeLock? = null

    /** Something covers the phone (a pocket, a cushion): some phones then turn the screen off by themselves, which is nobody's press. */
    @Volatile internal var covered = false

    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_SCREEN_OFF && !covered) onPressed.run()
        }
    }
    private val proximity = object : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) { covered = event.values[0] < minOf(event.sensor.maximumRange, 5f) }
        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
    }

    internal val volumeKeys = object : VolumeProvider(VOLUME_CONTROL_RELATIVE, 1, 1) {
        // 0 is the key let go.
        override fun onAdjustVolume(direction: Int) { if (direction != 0) onPressed.run() }
    }

    /** Each part on its own: a phone that refuses one still has the others, and the ring itself never depends on them. */
    @Synchronized
    fun start() {
        if (session != null) return
        part("screen off") { ContextCompat.registerReceiver(context, screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF), ContextCompat.RECEIVER_NOT_EXPORTED) }
        part("proximity") {
            val sensors = context.getSystemService(SensorManager::class.java)
            sensors?.getDefaultSensor(Sensor.TYPE_PROXIMITY)?.let { sensors.registerListener(proximity, it, SensorManager.SENSOR_DELAY_NORMAL, main) }
        }
        part("volume keys") {
            session = MediaSession(context, "desklink-ring").apply {
                setCallback(object : MediaSession.Callback() {}, main) // the volume keys come through its handler
                setPlaybackToRemote(volumeKeys)
                setPlaybackState(PlaybackState.Builder().setState(PlaybackState.STATE_PLAYING, 0, 1f).build())
                isActive = true
            }
        }
        part("light") {
            @Suppress("DEPRECATION") // the replacement is for a window of ours, and a ring has none over a lock screen
            screen = context.getSystemService(PowerManager::class.java)
                ?.newWakeLock(PowerManager.SCREEN_BRIGHT_WAKE_LOCK or PowerManager.ACQUIRE_CAUSES_WAKEUP, "desklink:ring")
                ?.apply { setReferenceCounted(false); acquire(RingVolume.RING_LIMIT_MS) }
        }
    }

    @Synchronized
    fun stop() {
        // First, so that the screen going dark again is not taken for a press.
        runCatching { context.unregisterReceiver(screenOff) }
        runCatching { context.getSystemService(SensorManager::class.java)?.unregisterListener(proximity) }
        covered = false
        runCatching { session?.release() }
        session = null
        runCatching { screen?.release() }
        screen = null
    }

    private fun part(name: String, run: () -> Unit) {
        runCatching(run).onFailure { Log.w("RingButtons", "A ring goes on without its $name", it) }
    }
}
