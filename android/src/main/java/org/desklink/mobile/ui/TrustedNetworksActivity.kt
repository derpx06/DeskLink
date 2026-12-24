/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.desklink.mobile.R
import org.desklink.mobile.helpers.TrustedNetworkHelper
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.screen.legacy.TrustedNetworksScreen

/**
 * "Trusted networks": look for computers on every network, or only on the Wi-Fi names in the list. Stored through
 * [TrustedNetworkHelper] (unchanged keys). Choosing names needs the location permission to read the Wi-Fi name: without it Allow all
 * stays on and the permission is asked for first; once it is granted the list opens.
 */
class TrustedNetworksActivity : AppCompatActivity() {
    private val helper: TrustedNetworkHelper by lazy { TrustedNetworkHelper(applicationContext) }
    private var allowAll by mutableStateOf(true)
    private var networks by mutableStateOf<List<String>>(emptyList())

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        val granted = PackageManager.PERMISSION_GRANTED in grantResults
        org.desklink.mobile.helpers.PermissionRecovery.onResult(this, granted)
        if (granted) chooseAllowAll(false)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        networks = helper.trustedNetworks
        allowAll = helper.allNetworksAllowed
        setContent {
            DeskLinkTheme(this) {
                TrustedNetworksScreen(
                    allowAll = allowAll,
                    networks = networks,
                    current = if (allowAll) null else helper.currentSSID,
                    onBack = ::finish,
                    onAllowAll = ::chooseAllowAll,
                    onAdd = { name -> save(networks + name) },
                    onRemove = { name -> save(networks - name) },
                )
            }
        }
    }

    private fun chooseAllowAll(on: Boolean) {
        if (helper.hasPermissions) {
            helper.allNetworksAllowed = on
            allowAll = on
        } else {
            allowAll = true // cannot be turned off without the permission
            PermissionsAlertDialogFragment.Builder()
                .setTitle(R.string.location_permission_needed_title)
                .setMessage(R.string.location_permission_needed_desc)
                // Android 12+ ignores a request for fine location that does not also ask for coarse.
                .setPermissions(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
                .setRequestCode(0)
                .create().show(supportFragmentManager, null)
        }
    }

    private fun save(list: List<String>) {
        networks = list
        helper.trustedNetworks = list
    }
}
