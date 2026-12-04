/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.helpers.ThreadHelper
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest

/**
 * `desklink.permissions` (docs/ANY-TO-ANY.md section 2): tells the peer what this device allows IT to do, on feature-ready and on
 * every change; and keeps what the peer says in [PeerPermissions]. A peer's packet is a report: the only thing it changes here is
 * that store.
 */
@LoadablePlugin
class PermissionsPlugin : Plugin() {
    override val displayName: String
        get() = context.getString(R.string.pref_plugin_permissions)

    override val description: String
        get() = context.getString(R.string.pref_plugin_permissions_desc)

    /** The rev the peer last heard from this link, so a resume that changed nothing sends nothing. */
    @Volatile private var lastRev: String? = null

    /** Feature-ready: the whole report, through delta resync (skipped when the peer's `have` holds this very rev). */
    override fun onFeatureReady() {
        val report = LocalPermissions.report(context, device)
        lastRev = report.rev
        device.sendSnapshot(SyncDigest.PERMISSIONS, report.rev, listOf(report.toPacket()))
    }

    /**
     * Something this device allows changed: the report goes if its content differs from the last one sent. Never through the delta
     * check: a `have` belongs to the start of the link, and the peer may hold a rev this device has since left and come back to.
     */
    fun sendReport() {
        if (!device.hasActiveWebRtcFeatureTransport) return
        val report = LocalPermissions.report(context, device)
        if (report.rev == lastRev) return
        lastRev = report.rev
        device.sendPacket(report.toPacket())
    }

    override fun onPacketReceived(np: NetworkPacket): Boolean {
        if (np.type != DeskLinkProtocol.PACKET_TYPE_PERMISSIONS) return false
        val report = PermissionReport.parse(np) ?: return false
        PeerPermissions.put(device.deviceId, report)
        return true
    }

    override val supportedPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS)

    override val outgoingPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS)
}

/** The places that know something this device allows changed call these; each is cheap and sends only when the report differs. */
object PermissionsReporter {
    fun changed(device: Device) {
        ThreadHelper.execute { runCatching { device.getPlugin(PermissionsPlugin::class.java)?.sendReport() } }
    }

    fun changed(context: android.content.Context, deviceId: String) {
        runCatching { DeskLinkApplication.getInstance().getDevice(deviceId) }.getOrNull()?.let(::changed)
    }

    /** Every paired peer: the app came to the front, accessibility or a permission changed, the screen locked or unlocked. */
    fun reportAll() {
        val devices = runCatching { DeskLinkApplication.getInstance().devices.values.filter { it.isPaired } }.getOrDefault(emptyList())
        devices.forEach(::changed)
    }
}
