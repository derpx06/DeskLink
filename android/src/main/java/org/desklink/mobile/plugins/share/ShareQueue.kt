/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.share

import android.content.Context
import org.json.JSONArray

/**
 * The files of one share that are still to be sent to a computer, by source URI, so a dropped link or a restarted app does not
 * lose all but the file in flight (that one is kept by the transfer manager and resumes by itself). Bounded; an entry goes when
 * its file is sent, handed to the transfer manager, or cannot be read any more.
 */
object ShareQueue {
    private const val PREFS = org.desklink.mobile.helpers.PerPeerState.SHARE_QUEUE
    const val MAX_PER_DEVICE = 100

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    @JvmStatic
    @Synchronized
    fun pending(context: Context, deviceId: String): List<String> = runCatching {
        val array = JSONArray(prefs(context).getString(deviceId, "[]"))
        (0 until array.length()).map { array.getString(it) }
    }.getOrDefault(emptyList())

    /** The files of ended share jobs that wait for the computer, by computer and by the job their row is shown under. */
    private val waiting = HashMap<String, HashMap<Long, List<String>>>()

    /** The share job [jobId] ended because the computer went away: [uris] are sent when it is back, unless its row is cancelled. */
    @JvmStatic
    @Synchronized
    fun waits(deviceId: String, jobId: Long, uris: List<String>) {
        waiting.getOrPut(deviceId) { HashMap() }[jobId] = uris
    }

    /** Cancel on the row of [jobId]: its files that wait are not sent. False when none did. */
    @Synchronized
    fun cancelWaiting(context: Context, deviceId: String, jobId: Long): Boolean {
        val uris = waiting[deviceId]?.remove(jobId) ?: return false
        save(context, deviceId, pending(context, deviceId) - uris.toSet())
        return true
    }

    /** The queue is being sent now, as a new job: the old rows go and no longer cancel anything. */
    @JvmStatic
    fun takenUp(deviceId: String) {
        val rows = synchronized(this) { waiting.remove(deviceId)?.keys.orEmpty() }
        rows.forEach(TransferProgress::cancel)
    }

    /** Appends [uris] (no duplicates), keeping at most [MAX_PER_DEVICE]; returns how many did not fit. */
    @JvmStatic
    @Synchronized
    fun add(context: Context, deviceId: String, uris: List<String>): Int {
        val all = (pending(context, deviceId) + uris).distinct()
        save(context, deviceId, all.take(MAX_PER_DEVICE))
        return (all.size - MAX_PER_DEVICE).coerceAtLeast(0)
    }

    @JvmStatic
    @Synchronized
    fun remove(context: Context, deviceId: String, uri: String) = save(context, deviceId, pending(context, deviceId) - uri)

    /**
     * A "link not ready" attempt for [deviceId]: how many in a row now. At [ShareFailure.MAX_NOT_READY_ATTEMPTS] the entries are
     * dropped and the caller offers "Send again" once (returns that count).
     */
    @JvmStatic
    @Synchronized
    fun notReady(context: Context, deviceId: String): Int {
        val n = prefs(context).getInt("attempts_$deviceId", 0) + 1
        prefs(context).edit().putInt("attempts_$deviceId", n).apply()
        return n
    }

    @JvmStatic
    @Synchronized
    fun sent(context: Context, deviceId: String) = prefs(context).edit().remove("attempts_$deviceId").apply()

    @JvmStatic
    @Synchronized
    fun forgetDevice(context: Context, deviceId: String) {
        waiting.remove(deviceId)
        prefs(context).edit().remove(deviceId).remove("attempts_$deviceId").apply()
    }

    private fun save(context: Context, deviceId: String, uris: List<String>) {
        val edit = prefs(context).edit()
        if (uris.isEmpty()) edit.remove(deviceId) else edit.putString(deviceId, JSONArray(uris).toString())
        edit.apply()
    }
}
