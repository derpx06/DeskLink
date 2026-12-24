package org.desklink.mobile.plugins.screen

import android.app.Service
import org.desklink.mobile.helpers.DeskNames
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue

/** Foreground MediaProjection owner for the WebRTC VP8 screen track. */
class PhoneScreenCaptureService : Service() {
    private var deviceId: String? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            // The notification's Stop: release the view on the desk, then the projection.
            DeskLinkApplication.getInstance().stopRemoteSession(deviceId)
            DeskLinkApplication.getInstance().getDevicePlugin(deviceId, ScreenControlPlugin::class.java)
                ?.onPhoneCaptureStopped(getString(R.string.screen_share_stopped))
            stopSelf()
            return START_NOT_STICKY
        }
        val incoming = intent?.getStringExtra(EXTRA_DEVICE_ID)
        if (isSecondShare(deviceId, incoming)) {
            // One projection, one computer: the first keeps its share and the second is told why, never retargeted.
            Log.w(TAG, "a second computer asked to see the screen while one is shared; refused")
            DeskLinkApplication.getInstance().reportWebRtcScreenCaptureFailure(incoming, REASON_BUSY)
            return START_NOT_STICKY
        }
        deviceId = incoming
        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, -1) ?: -1
        val data = intent?.let { getResultData(it) }
        if (deviceId.isNullOrBlank() || resultCode != android.app.Activity.RESULT_OK || data == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        startCapture(resultCode, data)
        return START_NOT_STICKY
    }

    private fun startCapture(resultCode: Int, data: Intent) {
        SessionLiveNotification.ensureChannel(this)
        val desk = DeskNames.of(deviceId)
        val stop = android.app.PendingIntent.getService(
            this,
            0,
            Intent(this, PhoneScreenCaptureService::class.java).setAction(ACTION_STOP),
            android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(this, SessionLiveNotification.CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(getString(R.string.transfer_note_title))
            .setSubText(desk)
            .setContentText(getString(R.string.screen_share_live_title, desk) + " · " + noticeText(this, desk, controlling = false, hearing = false))
            .setColor(SessionLiveNotification.color(this))
            .setOngoing(true)
            .setContentIntent(SessionLiveNotification.openApp(this, deviceId))
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(R.drawable.sym_stop_circle, getString(R.string.screen_share_stop), stop)
            .build()
        val started = enterForeground { type ->
            if (Build.VERSION.SDK_INT >= 29) startForeground(NOTIFICATION_ID, notification, type) else startForeground(NOTIFICATION_ID, notification)
        }
        if (!started) {
            DeskLinkApplication.getInstance().reportWebRtcScreenCaptureFailure(deviceId, "Android did not allow sharing the screen")
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return
        }
        sharingDeviceId = deviceId
        org.desklink.mobile.BackgroundService.instance?.recheckPowerLease()
        if (!DeskLinkApplication.getInstance().startWebRtcScreenCapture(deviceId, data)) {
            Log.w(TAG, "Could not start the authenticated DeskLink WebRTC screen track")
            // The link dropped while Android's sheet was up: say so here, the desk only sees a share that never came.
            org.desklink.mobile.ui.compose.components.DeskToast.show(this, getString(R.string.screen_share_link_lost, desk), true)
            DeskLinkApplication.getInstance().reportWebRtcScreenCaptureFailure(
                deviceId,
                "Could not start the DeskLink WebRTC screen track",
            )
            stopSelf()
        }
    }

    override fun onDestroy() {
        if (sharingDeviceId == deviceId) sharingDeviceId = null
        org.desklink.mobile.BackgroundService.instance?.recheckPowerLease()
        DeskLinkApplication.getInstance().stopWebRtcScreenCapture(deviceId)
        org.desklink.mobile.webrtc.ParkedScreen.drop(deviceId) // also when the computer has no coordinator just now
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    @Suppress("DEPRECATION")
    private fun getResultData(intent: Intent): Intent? =
        if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
        else intent.getParcelableExtra(EXTRA_RESULT_DATA)

    companion object {
        /** `reason` of the `screen-error` sent to a second computer (same word as the desk's "busy" for a view). */
        const val REASON_BUSY = "busy"

        /**
         * Enters the foreground for a share; true when it may go on. Android 14/15 refuse the projection type when the start came from
         * the background or the grant has lapsed. The service was started with startForegroundService, so it must still enter the
         * foreground before it stops, or Android kills the whole app ("did not then call startForeground"), every desk link with it:
         * then it does so as connectedDevice (declared for this service; its permissions are the ones BackgroundService already holds).
         */
        internal fun enterForeground(start: (type: Int) -> Unit): Boolean {
            if (runCatching { start(ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION) }.onFailure { Log.w(TAG, "foreground start refused", it) }.isSuccess) return true
            runCatching { start(ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE) }.onFailure { Log.w(TAG, "fallback foreground start refused", it) }
            return false
        }

        /** True when [incoming] is a different computer from the one [current] this service already shares with. */
        internal fun isSecondShare(current: String?, incoming: String?): Boolean =
            !current.isNullOrBlank() && !incoming.isNullOrBlank() && current != incoming

        /**
         * What the sharing notification says: that the computer sees the screen, and, when it is so, that it can also control the
         * phone and hears its sound. (It used to say only "stop at any time", whatever was going on.)
         */
        fun noticeText(context: Context, desk: String, controlling: Boolean, hearing: Boolean): String = buildList {
            if (controlling) add(context.getString(R.string.screen_share_live_controlling, desk))
            if (hearing) add(context.getString(R.string.screen_share_live_hearing, desk))
            add(context.getString(R.string.screen_share_live_text))
        }.joinToString(" · ")

        /** The share's notification follows what the computer can do now (control, sound). Safe to call at any time. */
        fun refreshNotice(context: Context) {
            val id = sharingDeviceId ?: return
            val app = DeskLinkApplication.getInstance()
            val waiting = org.desklink.mobile.webrtc.ParkedScreen.holds(id)
            val snapshot = app.webRtcCoordinator(id)?.remoteSessionSnapshot()
            if (snapshot == null && !waiting) return
            val controlling = snapshot != null && snapshot.hasControlLease && snapshot.direction == org.desklink.mobile.webrtc.WebRtcScreenDirection.PHONE_TO_DESKTOP
            val hearing = org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo == id
            val manager = androidx.core.app.NotificationManagerCompat.from(context)
            if (!manager.areNotificationsEnabled()) return
            val stop = android.app.PendingIntent.getService(
                context, 0, Intent(context, PhoneScreenCaptureService::class.java).setAction(ACTION_STOP),
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE,
            )
            val desk = DeskNames.of(id)
            val notification = NotificationCompat.Builder(context, SessionLiveNotification.CHANNEL)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(context.getString(R.string.transfer_note_title))
                .setSubText(desk)
                .setContentText(if (waiting) context.getString(R.string.screen_share_waiting, desk) else context.getString(R.string.screen_share_live_title, desk) + " · " + noticeText(context, desk, controlling, hearing))
                .setColor(SessionLiveNotification.color(context))
                .setOngoing(true)
                .setContentIntent(SessionLiveNotification.openApp(context, id))
                .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
                .addAction(R.drawable.sym_stop_circle, context.getString(R.string.screen_share_stop), stop)
                .build()
            runCatching { @Suppress("MissingPermission") manager.notify(NOTIFICATION_ID, notification) }
            // The share ended while this was being built: nothing is shared, so no notice may stay behind.
            if (sharingDeviceId == null) runCatching { manager.cancel(NOTIFICATION_ID) }
        }

        /** "Stop sharing" in the app: this phone's screen only. The terminals, the sound and a view of the computer's screen stay. */
        fun stopShare(context: Context, deviceId: String) {
            val app = DeskLinkApplication.getInstance()
            if (app.webRtcCoordinator(deviceId)?.remoteSessionSnapshot()?.direction == org.desklink.mobile.webrtc.WebRtcScreenDirection.PHONE_TO_DESKTOP) app.stopRemoteSession(deviceId)
            app.getDevicePlugin(deviceId, ScreenControlPlugin::class.java)?.onPhoneCaptureStopped(context.getString(R.string.screen_share_stopped))
            endFor(context, deviceId)
        }

        /** Ends the share with [deviceId] at once, running or waiting for its connection (it was unpaired). */
        fun endFor(context: Context, deviceId: String) {
            org.desklink.mobile.webrtc.ParkedScreen.drop(deviceId)
            if (sharingDeviceId == deviceId) context.stopService(Intent(context, PhoneScreenCaptureService::class.java))
        }

        private const val TAG = "DeskLink/PhoneScreen"
        private const val ACTION_STOP = "org.desklink.mobile.plugins.screen.STOP_PHONE_SCREEN"
        private const val NOTIFICATION_ID = 1701
        const val EXTRA_DEVICE_ID = "deviceId"
        const val EXTRA_RESULT_CODE = "resultCode"
        const val EXTRA_RESULT_DATA = "resultData"

        /** The computer this phone's screen is shared with right now, for Home's live row. */
        var sharingDeviceId by androidx.compose.runtime.mutableStateOf<String?>(null)
            @androidx.annotation.VisibleForTesting internal set
    }
}
