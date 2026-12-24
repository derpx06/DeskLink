/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.app.NotificationManager
import android.content.Context
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.preference.PreferenceManager

/**
 * "Forget this device" means all of it. Everything this phone holds for one paired computer is dropped here, from the one place
 * every way of ending a pairing passes through (the user's Unpair, the computer unpairing, a replaced record, a new identity).
 * What stays is what belongs to the person, not to the pairing: received files, the transfer history, files kept for a retry.
 */
object PeerState {
    /**
     * The default-preferences keys that belong to [deviceId]: every consent and choice stored as `<what>_<deviceId>` (glide,
     * typing, microphone, sound, extended screen, private notifications...) or `<what><deviceId>`. Pure, for tests.
     */
    fun preferenceKeys(allKeys: Collection<String>, deviceId: String): List<String> =
        if (deviceId.length < MIN_ID_LENGTH) emptyList() else allKeys.filter { it.endsWith(deviceId) || it.startsWith("${deviceId}_") }

    fun forget(context: Context, deviceId: String) {
        // Best effort, step by step: tidying up must never make an unpair look as if it failed.
        val app = runCatching { context.applicationContext }.getOrNull() ?: return
        runCatching { org.desklink.mobile.plugins.battery.DndSync.Restore.restoreNow(app, deviceId) }
        // Before the preferences go: the folders it used are read from them to release their grants.
        runCatching { org.desklink.mobile.plugins.gallery.GalleryWatcher.forgetDevice(app, deviceId) }
        runCatching {
            val prefs = PreferenceManager.getDefaultSharedPreferences(app)
            val keys = preferenceKeys(prefs.all.keys, deviceId)
            if (keys.isNotEmpty()) prefs.edit { keys.forEach(::remove) }
        }
        // The desk's notifications mirrored here (their texts are on the lock screen and in the shade).
        runCatching {
            val manager = ContextCompat.getSystemService(app, NotificationManager::class.java)
            val posted = manager?.activeNotifications.orEmpty().mapNotNull { it.tag }
            org.desklink.mobile.plugins.receivenotifications.DeskNotification.stale(posted, deviceId, emptySet()).forEach { manager?.cancel(it, 7330) }
        }
        PerPeerState.forget(app, deviceId)
        org.desklink.mobile.plugins.permissions.PeerPermissions.forget(deviceId)
        runCatching { org.desklink.mobile.plugins.share.TransferProgress.dropResuming(deviceId) }
        runCatching { org.desklink.mobile.plugins.share.TransferNotification.forget(app, deviceId) }
        runCatching { org.desklink.mobile.plugins.share.SendAgain.forgetDevice(app, deviceId) }
        runCatching { org.desklink.mobile.plugins.share.ShareQueue.forgetDevice(app, deviceId) }
        runCatching { org.desklink.mobile.plugins.folders.BucketEngine.forgetPeer(app, deviceId) }
        runCatching { org.desklink.mobile.webrtc.DeliveredTransfers.forgetDevice(app, deviceId) }
        runCatching { org.desklink.mobile.webrtc.FileTransferStore.forgetDevice(app, deviceId) }
        // The notes stay (they are the person's); what they remembered of that desk goes.
        runCatching { org.desklink.mobile.plugins.notes.NotesStore.forgetPeer(app, deviceId) }
        runCatching { org.desklink.mobile.plugins.contacts.ContactsPlugin.forgetDevice(deviceId) }
    }

    /**
     * The second sweep, after the transports are closed. Only if the computer is still unpaired under the generation that was
     * current when the unpair began: a fast re-pair of the same computer (a QR scan) has its consents, share queue and Bucket
     * state of the NEW pairing, and a late sweep must not wipe them.
     */
    fun forgetLate(context: Context, deviceId: String, unpairedGeneration: Long, currentGeneration: Long, paired: Boolean) {
        if (paired || currentGeneration != unpairedGeneration) return
        forget(context, deviceId)
    }

    private const val MIN_ID_LENGTH = 8
}
