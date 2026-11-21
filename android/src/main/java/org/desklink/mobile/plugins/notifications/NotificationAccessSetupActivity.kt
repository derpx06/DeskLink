/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.setContent
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.material3.Text
import androidx.compose.ui.res.stringResource
import org.desklink.mobile.R
import org.desklink.mobile.helpers.NotificationAccessRoute
import org.desklink.mobile.helpers.SystemSettingsOpener
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.DialogAction

/**
 * Notification access on a sideloaded or HyperOS phone (Android 13+ greys the switch as a "Restricted setting"):
 * App info → ⋮ → Allow restricted settings, then turn Notification access on. Closes itself once it is on.
 */
class NotificationAccessSetupActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: android.os.Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            DeskLinkTheme(this) {
                DeskDialog(
                    onDismissRequest = { finish() },
                    properties = androidx.compose.ui.window.DialogProperties(dismissOnClickOutside = false),
                    title = stringResource(R.string.notif_access_setup_title),
                    text = { Text(stringResource(R.string.notif_access_setup_steps)) },
                    confirm = DialogAction(stringResource(R.string.accessibility_setup_app_info)) {
                        SystemSettingsOpener.open(this@NotificationAccessSetupActivity, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
                    },
                    dismiss = DialogAction(stringResource(R.string.cancel)) { finish() },
                    extra = DialogAction(stringResource(R.string.notif_access_setup_open)) {
                        SystemSettingsOpener.open(this@NotificationAccessSetupActivity, Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                    },
                )
            }
        }
    }

    override fun onResume() {
        super.onResume()
        if (NotificationAccessRoute.enabled(this)) {
            DeskToast.system(this, R.string.notif_access_setup_done)
            finish()
        }
    }
}
