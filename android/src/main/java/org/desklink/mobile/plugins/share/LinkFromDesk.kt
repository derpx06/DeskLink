/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.share

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.desklink.mobile.R
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.plugins.clipboard.ClipboardListener

/**
 * Links (contract C3). The desk's `share.request {url}` becomes a heads-up "Open link from <desk>"
 * with Open and Copy: Android 10+ forbids starting the browser from the background. The other way,
 * "Send to computer" sends a shared text that is a whole URL as `url`.
 */
object LinkFromDesk {
    private const val EXTRA_URL = "url"
    private const val EXTRA_ID = "id"

    @JvmStatic
    fun show(context: Context, deskName: String, url: String) {
        val id = url.hashCode()
        val open = PendingIntent.getActivity(
            context, id,
            Intent(context, OpenActivity::class.java).putExtra(EXTRA_URL, url).putExtra(EXTRA_ID, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val copy = PendingIntent.getBroadcast(
            context, id,
            Intent(context, CopyReceiver::class.java).putExtra(EXTRA_URL, url).putExtra(EXTRA_ID, id),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(context, NotificationHelper.Channels.REQUESTS)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(context.getString(R.string.link_from_desk, deskName))
            .setContentText(url)
            .setContentIntent(open)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setAutoCancel(true)
            .addAction(0, context.getString(R.string.link_open), open)
            .addAction(0, context.getString(R.string.link_copy), copy)
            .build()
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.TIRAMISU &&
            androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.POST_NOTIFICATIONS) !=
            android.content.pm.PackageManager.PERMISSION_GRANTED
        ) {
            // Not lost without a word: the link itself, to be read, and why it could not be tapped.
            val said = context.getString(R.string.link_from_desk, deskName) + ": " + url
            android.os.Handler(android.os.Looper.getMainLooper()).post { org.desklink.mobile.ui.compose.components.DeskToast.show(context, said, true) }
            return
        }
        NotificationManagerCompat.from(context).notify(TAG, id, notification)
    }

    private const val TAG = "link-from-desk"

    /** "Open": the link opens and the notification goes (Android removes it for a tap on it, not for a button). Shows nothing itself. */
    class OpenActivity : android.app.Activity() {
        override fun onCreate(savedInstanceState: android.os.Bundle?) {
            super.onCreate(savedInstanceState)
            val url = intent.getStringExtra(EXTRA_URL)
            if (url != null && org.desklink.mobile.helpers.SystemSettingsOpener.tryStart(this, Intent(Intent.ACTION_VIEW, Uri.parse(url)))) {
                NotificationManagerCompat.from(this).cancel(TAG, intent.getIntExtra(EXTRA_ID, 0))
            } else org.desklink.mobile.ui.compose.components.DeskToast.system(this, R.string.link_no_app, long = true)
            finish()
        }
    }

    /** "Copy": on the clipboard as the desk's copy (never sent back), and the notification goes. */
    class CopyReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val url = intent.getStringExtra(EXTRA_URL) ?: return
            ClipboardListener.instance(context).setText(url)
            NotificationManagerCompat.from(context).cancel(TAG, intent.getIntExtra(EXTRA_ID, 0))
        }
    }
}
