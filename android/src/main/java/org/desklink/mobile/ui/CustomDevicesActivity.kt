/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui

import android.content.Context
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.preference.PreferenceManager
import kotlinx.coroutines.launch
import org.desklink.mobile.DeviceHost
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.showUndo
import org.desklink.mobile.ui.compose.screen.legacy.CustomDevicesScreen
import org.desklink.mobile.ui.compose.screen.legacy.CustomHostRow

/**
 * "Type the computer's address": the hosts that are dialled when discovery does not find the computer. The list is the comma-joined
 * `device_list_preference` of the default preferences (unchanged), sorted; each address is checked once for reachability.
 */
class CustomDevicesActivity : AppCompatActivity() {
    private val hosts = ArrayList<DeviceHost>()
    private var version by mutableIntStateOf(0)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        hosts.addAll(getCustomDeviceList(this))
        hosts.forEach(::check)
        setContent {
            DeskLinkTheme(this) {
                val snackbar = remember { SnackbarHostState() }
                val scope = rememberCoroutineScope()
                val words = Words(this)
                @Suppress("UNUSED_EXPRESSION") version
                CustomDevicesScreen(
                    rows = hosts.map { CustomHostRow(it.toString(), words.of(it)) },
                    snackbar = snackbar,
                    onBack = ::finish,
                    onSave = { editing, host -> save(editing, host) },
                    onDelete = { i ->
                        val removed = hosts.removeAt(i)
                        persist(this, hosts)
                        version++
                        scope.launch { snackbar.showUndo(getString(R.string.custom_device_deleted), getString(R.string.undo)) { hosts.add(i.coerceAtMost(hosts.size), removed); persist(this@CustomDevicesActivity, hosts); version++ } }
                    },
                )
            }
        }
    }

    private fun check(host: DeviceHost) = host.checkReachable { runOnUiThread { version++ } }

    private fun save(editing: Int, text: String) {
        val host = DeviceHost.toDeviceHostOrNull(text) ?: return
        if (editing in hosts.indices) hosts[editing] = host else hosts.add(host)
        hosts.sortBy { it.toString() }
        persist(this, hosts)
        version++
        check(host)
    }

    /** The words under an address: how long the check took, that it failed, or that it is still running. */
    private class Words(val context: Context) {
        fun of(host: DeviceHost): String {
            val ping = host.ping ?: return context.getString(R.string.ping_in_progress)
            return ping.latency?.let { context.getString(R.string.ping_result, it) } ?: context.getString(R.string.ping_failed)
        }
    }

    companion object {
        private const val KEY_CUSTOM_DEVLIST_PREFERENCE = "device_list_preference"
        private const val IP_DELIM = ","

        private fun persist(context: Context, list: List<DeviceHost>) {
            PreferenceManager.getDefaultSharedPreferences(context).edit().putString(KEY_CUSTOM_DEVLIST_PREFERENCE, list.joinToString(IP_DELIM)).apply()
        }

        /** The saved addresses, sorted; an invalid one in the preference (an old version) is skipped, not a crash. */
        @JvmStatic
        fun getCustomDeviceList(context: Context): ArrayList<DeviceHost> {
            val saved = PreferenceManager.getDefaultSharedPreferences(context).getString(KEY_CUSTOM_DEVLIST_PREFERENCE, "").orEmpty()
            val list = ArrayList<DeviceHost>()
            if (saved.isNotEmpty()) saved.split(IP_DELIM).mapNotNullTo(list) { DeviceHost.toDeviceHostOrNull(it) }
            list.sortBy { it.toString() }
            return list
        }
    }
}
