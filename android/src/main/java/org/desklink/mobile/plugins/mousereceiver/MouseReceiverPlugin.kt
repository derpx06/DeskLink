/*
 * SPDX-FileCopyrightText: 2021 SohnyBohny <sohny.bean@streber24.de>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.mousereceiver

import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.annotation.RequiresApi
import androidx.fragment.app.DialogFragment
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.ui.MainActivity
import org.desklink.mobile.ui.StartActivityAlertDialogFragment
import org.desklink.mobile.R
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import kotlin.math.ceil
import kotlin.math.floor

@LoadablePlugin
@RequiresApi(api = Build.VERSION_CODES.N)
class MouseReceiverPlugin : Plugin() {
    /** The link went away, or the plugin is unloaded: a drag the desk was holding is let go. */
    override fun onFeatureLost() = MouseReceiverService.releaseHeld()

    override fun onDestroy() = MouseReceiverService.releaseHeld()

    override fun checkRequiredPermissions(): Boolean {
        return AccessibilityGate.available(context)
    }

    override fun loadPluginWhenRequiredPermissionsMissing(): Boolean = true

    override val permissionExplanationDialog: DialogFragment
        get() = StartActivityAlertDialogFragment.Builder()
            .setTitle(R.string.mouse_receiver_plugin_description)
            .setMessage(R.string.mouse_receiver_no_permissions)
            .setPositiveButton(R.string.open_settings)
            .setNegativeButton(R.string.cancel)
            .setIntentAction(Settings.ACTION_ACCESSIBILITY_SETTINGS)
            .setStartForResult(true)
            .setRequestCode(MainActivity.RESULT_NEEDS_RELOAD)
            .create()

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        if (np.type != PACKET_TYPE_MOUSEPAD_REQUEST) {
            Log.e("MouseReceiverPlugin", "Invalid packet type for MouseReceiverPlugin: ${np.type}")
            return false
        }

        // Keys go to the focused field while the desk's pointer glides here (F4), or while the desk controls this phone's
        // shared screen (its Phone Screen window): there every key was dropped since typing without gliding was removed.
        // Never moved as a pointer. A key that reaches no field is logged and, for the Phone Screen window, reported
        // back (`input-focus`), so the desk says why instead of the key vanishing.
        if (np.has("key") || np.has("specialKey")) {
            val gliding = org.desklink.mobile.plugins.inputdevicesreceiver.Glide.isGliding(device.deviceId)
            val coordinator = org.desklink.mobile.DeskLinkApplication.getInstance().webRtcCoordinator(device.deviceId)
            if (!gliding && !takesKeys(coordinator?.remoteSessionSnapshot())) {
                keyDrops.dropped("no control of the shared screen")
                return false
            }
            val refusal = AccessibilityTyping.handle(np)
            refusal?.let(keyDrops::dropped)
            if (!gliding) coordinator?.reportTyping(refusal)
            return refusal == null
        }

        if (MouseReceiverService.instance == null) {
            pointerDrops.dropped("accessibility service not running")
            return false
        }

        // Motion keeps its fractions (the pointer adds them up); only a scroll is counted in whole units.
        val moveX = np.getDouble("dx", 0.0)
        val moveY = np.getDouble("dy", 0.0)
        val dx = moveX.let { if (it < 0) floor(it) else ceil(it) }.toInt()
        val dy = moveY.let { if (it < 0) floor(it) else ceil(it) }.toInt()
        val hasAbsolutePosition = np.has("x") && np.has("y")
        val x = np.getInt("x", 0)
        val y = np.getInt("y", 0)

        val isSingleClick = np.getBoolean("singleclick", false)
        val isDoubleClick = np.getBoolean("doubleclick", false)
        val isMiddleClick = np.getBoolean("middleclick", false)
        val isForwardClick = np.getBoolean("forwardclick", false)
        val isBackClick = np.getBoolean("backclick", false)

        val isRightClick = np.getBoolean("rightclick", false)
        val isSingleHold = np.getBoolean("singlehold", false)
        val isSingleRelease = np.getBoolean("singlerelease", false)
        val isScroll = np.getBoolean("scroll", false)

        if (isSingleClick || isDoubleClick || isMiddleClick || isRightClick || isSingleHold || isSingleRelease || isScroll || isForwardClick || isBackClick) {
            // Perform click
            when {
                isSingleClick -> {
                    return if (hasAbsolutePosition) MouseReceiverService.click(x, y)
                    else MouseReceiverService.click()
                }
                isDoubleClick -> { // two taps; Recents belongs to forwardclick only
                    return if (hasAbsolutePosition) MouseReceiverService.doubleClick(x, y)
                    else MouseReceiverService.doubleClick()
                }
                isMiddleClick -> {
                    // Log.i("MouseReceiverPlugin", "middleClick")
                    return MouseReceiverService.homeButton()
                }
                isRightClick -> {
                    // A touch screen's context menu is a long press at the pointer; Back is backclick only.
                    return if (hasAbsolutePosition) MouseReceiverService.longClick(x, y)
                    else MouseReceiverService.longClick()
                }
                isForwardClick -> {
                    return MouseReceiverService.recentButton()
                }
                isBackClick -> {
                    return MouseReceiverService.backButton()
                }
                isSingleHold -> {
                    // A WebRTC screen-view hold includes its absolute point.
                    // It begins a deterministic drag rather than toggling an
                    // old cursor/gesture from a previous control lease.
                    if (hasAbsolutePosition && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        return MouseReceiverService.longClickSwipe(x, y)
                    } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        return MouseReceiverService.longClickSwipe()
                    } else {
                        // Android 7.0/7.1: no live drag; it is played back as one swipe at release (LegacyDrag).
                        if (hasAbsolutePosition) MouseReceiverService.setPos(x, y)
                        return MouseReceiverService.legacyHold()
                    }
                }
                isSingleRelease -> {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        return MouseReceiverService.instance.stopSwipe()
                    }
                    if (hasAbsolutePosition) MouseReceiverService.setPos(x, y)
                    return MouseReceiverService.legacyRelease()
                }
                isScroll -> {
                    // Log.i("MouseReceiverPlugin", "scroll dx: $dx dy: $dy")
                    // Fractions count (a touchpad sends small steps; the service adds them up). The point rides along
                    // so the swipe starts where the desk's pointer is, not where an unordered move last got to.
                    if (hasAbsolutePosition) MouseReceiverService.setPos(x, y)
                    return MouseReceiverService.scroll(moveX, moveY)
                }
            }
        } else {
            // Mouse Move
            if (moveX != 0.0 || moveY != 0.0) {
                return MouseReceiverService.move(moveX, moveY)
            } else if (hasAbsolutePosition) {
                return MouseReceiverService.setPos(x, y)
            } else {
                // To hide the cursor once it crosses the barrier.
                MouseReceiverService.instance.hide(0)
            }
        }

        return super.onPacketReceived(np)
    }

    override val minSdk: Int
        get() = Build.VERSION_CODES.N

    override val displayName: String
        get() = context.getString(R.string.mouse_receiver_plugin_name)

    override val description: String
        get() = context.getString(R.string.mouse_receiver_plugin_description)

    override val supportedPacketTypes: Array<String> = arrayOf(PACKET_TYPE_MOUSEPAD_REQUEST)

    override val outgoingPacketTypes: Array<String> = emptyArray()

    /** Keys that reached no field: one warning every few seconds with a count and the reason (never the text). */
    private val keyDrops = org.desklink.mobile.webrtc.DropLog("MouseReceiverPlugin", now = { monotonicMs() }, sink = { Log.w("MouseReceiverPlugin", "keys: $it") })

    /** Pointer input with no accessibility service to move it: paced the same way (a drag is dozens a second). */
    private val pointerDrops = org.desklink.mobile.webrtc.DropLog("MouseReceiverPlugin", now = { monotonicMs() }, sink = { Log.w("MouseReceiverPlugin", "pointer: $it") })

    companion object {
        /** The drop logs' clock: monotonic, and plain JVM (the routing tests build this plugin without Android). */
        private fun monotonicMs() = System.nanoTime() / 1_000_000

        /** The desk holds control of this phone's screen, shared to it: its keys type here. */
        @JvmStatic
        fun takesKeys(snapshot: org.desklink.mobile.webrtc.WebRtcRemoteSessionController.Snapshot?): Boolean =
            snapshot != null && snapshot.hasControlLease && snapshot.direction == org.desklink.mobile.webrtc.WebRtcScreenDirection.PHONE_TO_DESKTOP

        private const val PACKET_TYPE_MOUSEPAD_REQUEST = DeskLinkProtocol.PACKET_TYPE_MOUSEPAD_REQUEST
    }
}
