/*
 * SPDX-FileCopyrightText: 2014 Albert Vaca Cintora <albertvaka@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.share

import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.extensions.isReadable
import android.content.Intent
import android.content.SharedPreferences
import android.os.Build
import android.os.Bundle
import android.os.Handler
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.launch
import android.os.Looper
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import org.desklink.mobile.ui.compose.components.DeskScreenFrame
import android.webkit.URLUtil
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.preference.PreferenceManager
import org.desklink.mobile.BackgroundService
import org.desklink.mobile.Device
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.extensions.getParcelableCompat
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.extensions.device.toUiModel
import org.desklink.mobile.ui.compose.model.device.DeviceUiModel
import org.desklink.mobile.ui.compose.screen.share.ShareScreen
import org.desklink.mobile.R

class ShareActivity : AppCompatActivity() {

    private lateinit var mSharedPrefs: SharedPreferences

    private var isRefreshing by mutableStateOf(value = false)
    private var uiDevices by mutableStateOf<List<DeviceUiModel>>(value = emptyList())
    private var intentHasUrl by mutableStateOf(value = false)

    private fun refreshDevicesAction() {
        isRefreshing = true

        BackgroundService.ForceRefreshConnections(context = this)

        lifecycleScope.launch { kotlinx.coroutines.delay(1500); isRefreshing = false }
    }

    private fun updateDeviceList() {
        val intent = intent
        val action = intent.action
        if (Intent.ACTION_SEND != action && Intent.ACTION_SEND_MULTIPLE != action) {
            finish()
            return
        }
        val devices = DeskLinkApplication.getInstance().devices.values
        this.intentHasUrl = doesIntentContainUrl(this, intent)
        this.uiDevices = devices
            .filter { device -> device.isPaired && (intentHasUrl || device.isReachable) }
            .map { it.toUiModel() }
    }

    private var sharing = false
    private var busy by mutableStateOf(false)

    private fun deviceClicked(
        device: Device,
        intentHasUrl: Boolean,
        intent: Intent
    ) {
        // A second tap while the first share is still being read must not send it twice.
        if (sharing) return
        sharing = true
        busy = true
        val plugin: SharePlugin? =
            DeskLinkApplication.getInstance().getDevicePlugin(
                deviceId = device.deviceId,
                pluginClass = SharePlugin::class.java
            )
        if (intentHasUrl && !device.isReachable) {
            // Store the URL to be delivered once device becomes online
            storeUrlForFutureDelivery(
                device = device,
                url = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
            )
        } else if (plugin != null) {
            // Off the main thread: each shared item is opened, queried and held (a cloud item is downloaded by its
            // provider), up to a hundred of them, which was an ANR. The activity stays until the reads are done: its
            // read grant on the items ends with it.
            sendingNow = true
            live = java.lang.ref.WeakReference(this)
            val main = android.os.Handler(android.os.Looper.getMainLooper())
            org.desklink.mobile.helpers.ThreadHelper.execute {
                var shared = false
                try {
                    shared = runShare({ plugin.share(it) }, intent)
                } finally {
                    // The live instance: a rotation meanwhile replaced the one that was tapped.
                    main.post {
                        sendingNow = false
                        // Never a silent return to Home: a share that could not be read says so.
                        if (!shared) DeskToast.system(applicationContext, failureMessage(intent), true)
                        live?.get()?.finish()
                    }
                }
            }
            return
        } else {
            // No sharing plugin for this computer: nothing was sent.
            DeskToast.system(this, R.string.share_unavailable_toast, true)
        }
        finish()
    }

    private fun storeUrlForFutureDelivery(
        device: Device,
        url: String?
    ) {
        val key = KEY_UNREACHABLE_URL_LIST + device.deviceId
        val oldUrlSet = mSharedPrefs.getStringSet(key, null)
        // According to the API docs, we should not directly modify the set returned above
        val newUrlSet = mutableSetOf<String>()
        url?.let { urlSet -> newUrlSet.add(urlSet) }
        if (oldUrlSet != null) {
            newUrlSet.addAll(oldUrlSet)
        }

        mSharedPrefs.edit().putStringSet(key, newUrlSet).apply()
        DeskToast.system(this, getString(R.string.unreachable_share_toast), true)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        if (!intent.isReadable()) {
            DeskToast.system(this, R.string.share_unreadable_toast, true)
            return finish()
        }
        // Recreated (a rotation) while the share is read: not again; and if it was done meanwhile, nothing is left to do.
        if (savedInstanceState?.getBoolean(KEY_SHARING) == true) {
            if (!sendingNow) return finish()
            sharing = true
            busy = true
            live = java.lang.ref.WeakReference(this)
        }

        mSharedPrefs = PreferenceManager.getDefaultSharedPreferences(this)

        setContent {
            DeskLinkTheme(this) {
                DeskScreenFrame(
                    onBack = ::finish,
                    actions = {
                        IconButton(onClick = { refreshDevicesAction() }) {
                            Icon(painterResource(R.drawable.sym_refresh), contentDescription = stringResource(R.string.refresh), tint = org.desklink.mobile.ui.compose.tokens.text)
                        }
                    },
                ) {
                ShareScreen(
                    devices = uiDevices,
                    intentHasUrl = intentHasUrl,
                    isRefreshing = isRefreshing,
                    isSending = busy,
                    onDeviceClick = { deviceId ->
                        val device = DeskLinkApplication.getInstance().getDevice(id = deviceId)
                            ?: return@ShareScreen
                        deviceClicked(
                            device = device,
                            intentHasUrl = intentHasUrl,
                            intent = intent
                        )
                    },
                    onRefresh = { refreshDevicesAction() }
                )
                }
                confirming?.let { c ->
                    val armed = org.desklink.mobile.ui.compose.components.rememberArmed()
                    org.desklink.mobile.ui.compose.components.ConfirmSendDialog(
                        c.device.name, c.what, armed,
                        onSend = { confirming = null; deviceClicked(device = c.device, intentHasUrl = doesIntentContainUrl(this@ShareActivity, c.intent), intent = c.intent) },
                        onCancel = { finish() },
                    )
                }
            }
        }
    }

    override fun onStart() {
        super.onStart()

        val intent = intent
        // A device named in the intent (a direct-share target, or any app that can address this activity) is only a
        // suggestion: it is never shared to without the person's "Send" on a sheet that says what and to whom.
        val deviceId = ShareEntry.suggestedDevice(
            intent.getStringExtra("deviceId"),
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) intent.getStringExtra(Intent.EXTRA_SHORTCUT_ID) else null,
            DeskLinkApplication.getInstance().devices.values.filter { it.isPaired }.map { it.deviceId }.toSet(),
        )
        if (deviceId != null) {
            if (confirming == null) confirmShare(deviceId, intent)
        } else {
            DeskLinkApplication.getInstance().addDeviceListChangedCallback(key = "ShareActivity") {
                runOnUiThread { updateDeviceList() }
            }
            BackgroundService.ForceRefreshConnections(context = this) // force a network re-discover
            updateDeviceList()
        }
    }

    /** "Send to <desk>?" while it waits for the person's Send: the computer, what is sent, and the intent to send. */
    private class Confirm(val device: Device, val what: String, val intent: Intent)
    private var confirming by mutableStateOf<Confirm?>(null)

    /** "Send to <desk>?" with what is being sent; nothing leaves before Send. */
    private fun confirmShare(deviceId: String, intent: Intent) {
        val device = DeskLinkApplication.getInstance().getDevice(id = deviceId) ?: return finish()
        // Files cannot wait for a computer that is away (only a link can): said now, not after the person has tapped Send.
        if (!doesIntentContainUrl(this, intent) && !device.isReachable) {
            DeskToast.system(this, getString(R.string.share_desk_away, device.name), true)
            return finish()
        }
        val what = ShareEntry.summary(
            this, sentText(this, intent),
            ShareUris.fromOutside(this, streamUris(intent)),
            if (Intent.ACTION_SEND_MULTIPLE == intent.action) streamUris(intent).size else if (intent.hasExtra(Intent.EXTRA_STREAM)) 1 else 0,
        )
        confirming = Confirm(device, what, intent)
    }

    override fun onStop() {
        DeskLinkApplication.getInstance().removeDeviceListChangedCallback(key = "ShareActivity")
        super.onStop()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(KEY_SHARING, sharing)
    }

    companion object {
        /** What to tell the person when nothing was sent: a file that could not be read, or nothing found to share. */
        internal fun failureMessage(intent: Intent): Int =
            if (intent.hasExtra(Intent.EXTRA_STREAM) || Intent.ACTION_SEND_MULTIPLE == intent.action) R.string.share_unreadable_toast
            else R.string.share_nothing_toast

        /** The text of [intent] that is sent. With files there is none: only they go, so their caption or link is not promised on the sheet. */
        internal fun sentText(context: android.content.Context, intent: Intent): String? =
            if (ShareUris.fromOutside(context, streamUris(intent)).isNotEmpty()) null
            else intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()

        /** A link by itself, which can wait for a computer that is away; a picture shared with its link is a file. */
        internal fun doesIntentContainUrl(context: android.content.Context, intent: Intent): Boolean {
            val text = sentText(context, intent)
            return URLUtil.isHttpUrl(text) || URLUtil.isHttpsUrl(text)
        }

        /** Runs [share] on [intent]: whether it handed something on; a read that throws (a revoked grant) is a failure, not a crash. */
        internal fun runShare(share: (Intent) -> Boolean, intent: Intent): Boolean =
            runCatching { share(intent) }.getOrDefault(false)

        /** The shared Uris, whatever else another app put in the list (an Intent in it crashed the confirm sheet). */
        internal fun streamUris(intent: Intent): List<android.net.Uri> =
            if (Intent.ACTION_SEND_MULTIPLE == intent.action) ShareIntake.streams(intent)
            else listOfNotNull(runCatching { intent.getParcelableCompat<android.net.Uri>(Intent.EXTRA_STREAM) }.getOrNull())

        private const val KEY_SHARING = "sharing"
        /** A share is being read (main thread only). */
        private var sendingNow = false
        /** The instance showing now, which finishes when the reads are done. */
        private var live: java.lang.ref.WeakReference<ShareActivity>? = null
        private const val KEY_UNREACHABLE_URL_LIST = "key_unreachable_url_list"
    }
}