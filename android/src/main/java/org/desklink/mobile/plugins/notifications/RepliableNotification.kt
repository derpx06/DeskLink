/*
 * SPDX-FileCopyrightText: 2026 Albert Vaca Cintora <wolff@julianwolff.de>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/
package org.desklink.mobile.plugins.notifications

import android.app.PendingIntent
import android.app.RemoteInput
import java.util.UUID

internal data class RepliableNotification(
    val id: String,
    /** The notification's own key: what the desk's card is known by. */
    val key: String,
    var pendingIntent: PendingIntent,
    val remoteInputs: List<RemoteInput>,
    var packageName: String,
) {
    companion object {
        /** The same notification key always has the same reply id, so the desk's id survives a re-post and a new plugin instance. */
        fun idFor(key: String): String = UUID.nameUUIDFromBytes(key.toByteArray()).toString()
    }
}