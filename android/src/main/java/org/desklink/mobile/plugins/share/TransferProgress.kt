/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.share

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * The file transfers going on now, one row each, as their notification shows them, for Home's transfer row. Written by
 * [UploadNotification] and [ReceiveNotification], so the row and the notification never disagree.
 */
object TransferProgress {
    data class Transfer(
        val deviceId: String,
        val jobId: Long,
        val upload: Boolean,
        val title: String,
        /** 0–100, or null while the size is unknown. */
        val percent: Int?,
        val finished: Boolean = false,
        val failed: Boolean = false,
        val updatedAt: Long = SystemClock.elapsedRealtime(),
        /** The whole job's size; 0 when unknown. */
        val totalBytes: Long = 0,
        /** Smoothed; 0 until two updates are known. */
        val bytesPerSecond: Long = 0,
        /** The link went away mid-send: it continues by itself when the desk is back. */
        val resuming: Boolean = false,
        /** A received file is whole and is being copied into place. */
        val saving: Boolean = false,
    )

    /** A finished transfer stays on Home this long. */
    const val SHOW_FINISHED_MS = 5_000L

    /** By job, in the order they started: a second transfer never takes the row (and its Cancel) of the one on show. */
    private var rows by mutableStateOf(emptyMap<Long, Transfer>())

    /** When each job last reported anything, its percent moved or not: a cut link reports nothing. */
    private val heard = java.util.concurrent.ConcurrentHashMap<Long, Long>()

    /** Something of [jobId] crossed just now (its percent may stay the same for a while on a large file). */
    @JvmStatic
    fun heard(jobId: Long) { heard[jobId] = SystemClock.elapsedRealtime() }

    /** The speed worth showing: none once nothing has been heard for [QUIET_MS]. */
    fun speed(row: Transfer, now: Long = SystemClock.elapsedRealtime()): Long =
        row.bytesPerSecond.takeIf { now - maxOf(row.updatedAt, heard[row.jobId] ?: 0L) < QUIET_MS } ?: 0L

    private const val QUIET_MS = 3_000L

    /** The one that moved last, whichever computer it is with. */
    val current: Transfer? get() = rows.values.maxByOrNull { it.updatedAt }

    @Synchronized
    private fun change(edit: (Map<Long, Transfer>) -> Map<Long, Transfer>) {
        val now = SystemClock.elapsedRealtime()
        rows = edit(rows).filterValues { !it.finished || it.resuming || now - it.updatedAt < SHOW_FINISHED_MS }
        heard.keys.retainAll(rows.keys)
    }

    @JvmStatic
    @JvmOverloads
    fun update(deviceId: String, jobId: Long, upload: Boolean, title: String?, percent: Int?, totalBytes: Long = 0) {
        heard(jobId)
        val previous = rows[jobId]?.takeIf { it.deviceId == deviceId }
        val now = SystemClock.elapsedRealtime()
        val total = totalBytes.takeIf { it > 0 } ?: previous?.totalBytes ?: 0
        val speed = if (previous != null && total > 0 && percent != null && previous.percent != null && now > previous.updatedAt) {
            val instant = (percent - previous.percent).coerceAtLeast(0) * total / 100 * 1000 / (now - previous.updatedAt)
            if (previous.bytesPerSecond == 0L) instant else (previous.bytesPerSecond * 3 + instant) / 4
        } else {
            previous?.bytesPerSecond ?: 0
        }
        // Percent moves in whole steps: keep the last measurement until it moves again.
        if (previous != null && !previous.resuming && percent == previous.percent && title == previous.title) return
        val row = Transfer(deviceId, jobId, upload, title ?: previous?.title.orEmpty(), percent ?: previous?.percent, updatedAt = now, totalBytes = total, bytesPerSecond = speed)
        change { all ->
            // A send that waited for the computer goes on as a new job: its old waiting row goes, those of other sends stay.
            (if (previous == null && upload) all.filterValues { !(it.resuming && it.upload && it.deviceId == deviceId && it.title == row.title) } else all) + (jobId to row)
        }
        // The Transfers widget: at the start and every 10 %, not on every step.
        if (previous == null || (percent ?: 0) / 10 != (previous.percent ?: 0) / 10) widgets()
        notify { TransferNotification.progress(deviceId, jobId, upload, title ?: previous?.title.orEmpty(), percent ?: previous?.percent, total) }
    }

    /** The unified notification is told of every change; it must never break a transfer (nor a plain JVM test with no app). */
    private inline fun notify(block: () -> Unit) { runCatching { block() } }

    private fun widgets() { runCatching { org.desklink.mobile.DeskLinkApplication.getInstance().let { org.desklink.mobile.ui.surfaces.DeskSurfaces.refresh(it) } } }

    /** The file arrived whole and is being put in place: no percentage, but not finished either. */
    @JvmStatic
    fun saving(deviceId: String, jobId: Long, title: String, totalBytes: Long) {
        change { it + (jobId to Transfer(deviceId, jobId, upload = false, title = title, percent = null, totalBytes = totalBytes, saving = true)) }
        widgets()
        notify { TransferNotification.saving(deviceId, jobId, title, totalBytes) }
    }

    @JvmStatic
    fun finish(jobId: Long, title: String, failed: Boolean) {
        change { all -> all[jobId]?.let { all + (jobId to it.copy(title = it.title.ifEmpty { title }, finished = true, failed = failed, resuming = false, updatedAt = SystemClock.elapsedRealtime())) } ?: all }
        widgets()
        notify { TransferNotification.ended(jobId, failed) }
    }

    /** Paused by a lost link, not failed: the next connection resumes it. */
    @JvmStatic
    fun resuming(jobId: Long) {
        change { all -> all[jobId]?.let { all + (jobId to it.copy(resuming = true, bytesPerSecond = 0, updatedAt = SystemClock.elapsedRealtime())) } ?: all }
        widgets()
        notify { TransferNotification.resuming(jobId) }
    }

    /** The paused send for [deviceId] will never resume (discarded): its "resumes when back" row goes. */
    @JvmStatic
    fun dropResuming(deviceId: String) {
        dropWaitingReceives(deviceId)
        dropResumingSends(deviceId)
    }

    @JvmStatic
    fun dropResumingSends(deviceId: String) {
        change { all -> all.filterValues { !(it.deviceId == deviceId && it.resuming && it.upload) } }
        widgets()
        notify { TransferNotification.dropWaiting(deviceId) }
    }

    /** A receive cut by a lost link: its row says it waits, and the same id moves on when the computer sends the rest. */
    @JvmStatic
    fun suspended(jobId: Long) {
        change { all -> all[jobId]?.let { all + (jobId to it.copy(resuming = true, bytesPerSecond = 0, updatedAt = SystemClock.elapsedRealtime())) } ?: all }
        widgets()
        notify { TransferNotification.suspended(jobId) }
    }

    /** The computer has been back a while and did not go on with these receives (cancelled there): their waiting rows go. */
    fun dropWaitingReceives(deviceId: String) = change { all -> all.filterValues { !(it.deviceId == deviceId && it.resuming && !it.upload) } }

    @JvmStatic
    fun cancel(jobId: Long) {
        change { it - jobId }
        widgets()
        notify { TransferNotification.cancelled(jobId) }
    }

    /** The same Cancel as the transfer's notification. */
    fun cancelIntent(context: android.content.Context, transfer: Transfer): android.content.Intent =
        android.content.Intent(context, ShareBroadcastReceiver::class.java)
            .setAction(SharePlugin.ACTION_CANCEL_SHARE)
            .putExtra(SharePlugin.CANCEL_SHARE_DEVICE_ID_EXTRA, transfer.deviceId)
            .putExtra(SharePlugin.CANCEL_SHARE_BACKGROUND_JOB_ID_EXTRA, transfer.jobId)

    /**
     * What Home shows for [deviceId] now: the first one still running (it keeps the row until it ends), else one that waits for the
     * computer, else the one that finished in the last few seconds.
     */
    fun visibleFor(deviceId: String, now: Long = SystemClock.elapsedRealtime()): Transfer? {
        val mine = rows.values.filter { it.deviceId == deviceId }
        return mine.firstOrNull { !it.finished && !it.resuming } ?: mine.firstOrNull { it.resuming }
            ?: mine.lastOrNull { now - it.updatedAt < SHOW_FINISHED_MS }
    }

    /** The other transfers with [deviceId] that have not ended, beside the one [visibleFor] shows. */
    fun othersFor(deviceId: String): List<Transfer> {
        val shown = visibleFor(deviceId)?.jobId
        return rows.values.filter { it.deviceId == deviceId && !it.finished && it.jobId != shown }
    }

    /** One that failed with [deviceId] in the last few seconds, whatever else is running. */
    fun failedFor(deviceId: String, now: Long = SystemClock.elapsedRealtime()): Transfer? =
        rows.values.lastOrNull { it.deviceId == deviceId && it.finished && it.failed && now - it.updatedAt < SHOW_FINISHED_MS }

    /** The transfers with [deviceId] that have not ended. */
    fun liveIds(deviceId: String): LongArray = rows.values.filter { it.deviceId == deviceId && !it.finished }.map { it.jobId }.toLongArray()

    /** Cancels what [visibleFor] shows for [deviceId]; false when nothing was running. */
    fun cancelShown(context: android.content.Context, deviceId: String): Boolean {
        val running = visibleFor(deviceId)?.takeIf { !it.finished } ?: return false
        context.sendBroadcast(cancelIntent(context, running))
        return true
    }
}
