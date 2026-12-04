/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.introduce

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.R
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.PluginFactory.LoadablePlugin
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol

/** `desklink.introduce` (docs/ANY-TO-ANY.md section 5.2): a paired device offers this one another; a report that grants nothing. */
@LoadablePlugin
class IntroducePlugin : Plugin() {
    override val displayName: String get() = context.getString(R.string.pref_plugin_introduce)
    override val description: String get() = context.getString(R.string.pref_plugin_introduce_desc)

    override fun onPacketReceived(np: NetworkPacket): Boolean =
        np.type == DeskLinkProtocol.PACKET_TYPE_INTRODUCE && Introductions.onPacket(device, np)

    override val supportedPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_INTRODUCE)
    override val outgoingPacketTypes: Array<String> = arrayOf(DeskLinkProtocol.PACKET_TYPE_INTRODUCE)
}
