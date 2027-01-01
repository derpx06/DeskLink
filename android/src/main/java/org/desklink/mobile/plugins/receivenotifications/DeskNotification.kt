/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.receivenotifications

import org.desklink.mobile.NetworkPacket

/**
 * A desk notification shown on the phone (contract C1): `desklink.notification` desk -> phone with
 * `id` ("desk:…"), `appName`, `title`, `text`, `time`, `isClearable`, `silent`. The KDE form
 * (`ticker` instead of `title`/`text`) is still read.
 */
data class DeskNotification(
    val id: String,
    val appName: String,
    val title: String,
    val text: String,
    val time: Long,
    val clearable: Boolean,
    val silent: Boolean,
    val cancel: Boolean,
) {
    companion object {
        private const val MAX_TITLE = 256
        private const val MAX_TEXT = 4096

        /** Null when the packet names nothing to show (no id, or no words at all). */
        fun parse(np: NetworkPacket): DeskNotification? {
            val id = np.getString("id", "").take(MAX_TITLE)
            if (id.isEmpty()) return null
            val cancel = np.getBoolean("isCancel", false)
            val appName = np.getString("appName", "").take(MAX_TITLE)
            val text = np.getString("text", "").ifEmpty { np.getString("ticker", "") }.take(MAX_TEXT)
            val title = np.getString("title", "").ifEmpty { appName }.take(MAX_TITLE)
            if (!cancel && title.isEmpty() && text.isEmpty()) return null
            return DeskNotification(
                id = id,
                appName = appName,
                title = title,
                text = text,
                time = np.getLong("time", 0L),
                clearable = np.getBoolean("isClearable", true),
                silent = np.getBoolean("silent", false),
                cancel = cancel,
            )
        }

        /** One namespace per desk: two desks may both have a "desk:1". */
        fun tag(deviceId: String, id: String) = "$deviceId/$id"

        /** Whether [note] counts against the limit of new ones a minute: a resync (silent) and an update of one in [posted] do not. */
        fun counts(note: DeskNotification, deviceId: String, posted: Collection<String>) =
            !note.silent && tag(deviceId, note.id) !in posted

        fun channelId(deviceId: String) = "desk_notifications_$deviceId"

        /** How many of one desk's notifications the shade holds; Android drops an app's new ones past 50, DeskLink's own too. */
        const val SHADE_CAP = 24

        /**
         * [deviceId]'s newest [cap] stay in the shade, newest by the desk's own time: the shown tags to take down, and whether
         * [incoming] (tag, time) is posted at all. By the notification's time, not when it was posted here: a resync re-posting the
         * same set (oldest first) used to evict on every post and churn the shade. [shown] is (tag, time) of what it holds now.
         */
        fun overCap(
            shown: List<Pair<String, Long>>,
            incoming: Pair<String, Long>,
            deviceId: String,
            cap: Int = SHADE_CAP,
        ): Pair<List<String>, Boolean> {
            val prefix = "$deviceId/"
            val out = (shown.filter { it.first.startsWith(prefix) && it.first != incoming.first } + incoming)
                .sortedWith(compareByDescending<Pair<String, Long>> { it.second }.thenBy { it.first })
                .drop(cap)
                .map { it.first }
            return out.filter { it != incoming.first } to (incoming.first !in out)
        }

        /** Posted tags of [deviceId] whose id is not in [keep]: the desk no longer has them. */
        fun stale(posted: Collection<String>, deviceId: String, keep: Set<String>): List<String> {
            val prefix = "$deviceId/"
            return posted.filter { it.startsWith(prefix) && it.removePrefix(prefix) !in keep }
        }
    }
}
