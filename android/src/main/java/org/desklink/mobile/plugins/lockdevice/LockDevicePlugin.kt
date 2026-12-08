/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.lockdevice

import android.app.KeyguardManager
import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.annotation.RequiresApi
import androidx.fragment.app.DialogFragment
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.plugins.mousereceiver.MouseReceiverService
import org.desklink.mobile.ui.MainActivity
import org.desklink.mobile.ui.StartActivityAlertDialogFragment
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol

@LoadablePlugin
@RequiresApi(Build.VERSION_CODES.P)
class LockDevicePlugin : Plugin() {
    override val displayName: String
        get() = context.getString(R.string.pref_plugin_lockdevice)

    override val description: String
        get() = context.getString(R.string.pref_plugin_lockdevice_desc)

    override val minSdk: Int
        get() = Build.VERSION_CODES.P

    override fun checkRequiredPermissions(): Boolean = org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context)

    override fun loadPluginWhenRequiredPermissionsMissing(): Boolean = true

    override val permissionExplanationDialog: DialogFragment
        get() = StartActivityAlertDialogFragment.Builder()
            .setTitle(R.string.pref_plugin_lockdevice)
            .setMessage(R.string.lockdevice_no_permissions)
            .setPositiveButton(R.string.open_settings)
            .setNegativeButton(R.string.cancel)
            .setIntentAction(Settings.ACTION_ACCESSIBILITY_SETTINGS)
            .setStartForResult(true)
            .setRequestCode(MainActivity.RESULT_NEEDS_RELOAD)
            .create()

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        if (np.type != PACKET_TYPE_LOCK_REQUEST && np.type != PACKET_TYPE_LOCK) {
            Log.e(LOG_TAG, "Invalid packet type for LockDevicePlugin: ${np.type}")
            return false
        }

        if (np.has("requestLocked")) {
            sendLockState()
        }

        // The desk's answer to this phone's Lock tap: said once it is true, not when the tap was sent (UNLOCK-1).
        if (np.type == PACKET_TYPE_LOCK && np.has("lockResult")) {
            val message = context.getString(if (np.getBoolean("lockResult")) R.string.home_locked else R.string.home_lock_failed, device.name)
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                org.desklink.mobile.ui.compose.components.DeskToast.show(context, message)
            }
        }

        // Only a `.request` may instruct this device. `desklink.lock` is the
        // peer reporting *its own* lock state, and reading its `isLocked` as a
        // command meant the desktop's confirmation of a lock the user asked for
        // immediately locked this phone as well.
        //
        // This mirrors the split the desktop enforces: it takes `desklink.lock`
        // only as this report (a failed `lockResult` is told to the person
        // there) in its own handler, which never locks or unlocks the desk.
        val requestedLockState = when {
            np.type != PACKET_TYPE_LOCK_REQUEST -> null
            // `isLocked` is the report's key, never an instruction, even on a request.
            np.has("setLocked") -> np.getBoolean("setLocked")
            else -> null
        }

        return when (requestedLockState) {
            true -> {
                org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.acquire(context)
                val locked = MouseReceiverService.powerButton()
                org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.sessionEnded(context)
                sendLockResult(locked)
                true
            }
            false -> {
                sendLockResult(false)
                false
            }
            null -> np.has("requestLocked")
        }
    }

    override fun getUiMenuEntries(): List<PluginUiMenuEntry> = listOf(
        PluginUiMenuEntry(context.getString(R.string.lock_remote_device)) {
            val np = NetworkPacket(PACKET_TYPE_LOCK_REQUEST)
            np["setLocked"] = true
            device.sendUserAction(np)
        }
    )

    private fun sendLockResult(result: Boolean) {
        val resultPacket = NetworkPacket(PACKET_TYPE_LOCK)
        resultPacket["lockResult"] = result
        device.sendPacket(resultPacket)
        sendLockState()
    }

    private fun sendLockState() {
        val statePacket = NetworkPacket(PACKET_TYPE_LOCK)
        statePacket["isLocked"] = isDeviceLocked()
        device.sendPacket(statePacket)
    }

    private fun isDeviceLocked(): Boolean {
        val keyguardManager = context.getSystemService(KeyguardManager::class.java)
        return keyguardManager?.isKeyguardLocked ?: false
    }

    override val supportedPacketTypes: Array<String> = arrayOf(PACKET_TYPE_LOCK, PACKET_TYPE_LOCK_REQUEST)

    override val outgoingPacketTypes: Array<String> = arrayOf(PACKET_TYPE_LOCK, PACKET_TYPE_LOCK_REQUEST)

    companion object {
        private const val LOG_TAG = "LockDevicePlugin"
        private const val PACKET_TYPE_LOCK = DeskLinkProtocol.PACKET_TYPE_LOCK
        private const val PACKET_TYPE_LOCK_REQUEST = DeskLinkProtocol.PACKET_TYPE_LOCK_REQUEST
    }
}
