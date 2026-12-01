/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.ui.compose.screen.devices

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.ui.Alignment
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.permissions.Compat
import org.desklink.mobile.plugins.permissions.Effective
import org.desklink.mobile.plugins.permissions.Negotiation
import org.desklink.mobile.plugins.permissions.Neutral
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.plugins.permissions.PermissionReport
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.RowGroup
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.connectionShort
import org.desklink.mobile.ui.compose.screen.settings.SettingsColumn
import org.desklink.mobile.ui.compose.tokens

/** One paired device as "Your devices" shows it: no Android types, so a test can build and read it. */
data class YourDevice(
    val id: String,
    val name: String,
    val kind: PeerKind,
    val connection: DeviceConnection,
    val rttMs: Int?,
    /** Features that can work with it now, of [total]. */
    val available: Int,
    val total: Int,
    /** Features this pair can never do (the compat matrix): shown greyed, with the reason, never hidden. */
    val notHere: List<String>,
    /** Both ends can be offered to another device (a live feature transport that takes `desklink.introduce`). */
    val introducible: Boolean,
)

/** "Offer to connect A and B". */
data class OfferPair(val a: YourDevice, val b: YourDevice)

object YourDevices {
    /** The effective view of every feature with one peer: [negotiation] from the real handover, [report] its own grants. */
    fun summarise(kind: PeerKind, negotiation: Negotiation, report: PermissionReport?): Triple<Int, Int, List<String>> {
        val effective = Neutral.KEYS.associateWith { Compat.effective(PeerKind.PHONE, kind, negotiation, it, report) }
        val notHere = effective.filterValues { it == Effective.Disabled(Neutral.NOT_SUPPORTED) }.keys.toList()
        return Triple(effective.count { it.value == Effective.Enabled }, Neutral.KEYS.size, notHere)
    }

    /** Every two devices that can be offered to each other: both introducible, whatever else they are. */
    fun offers(devices: List<YourDevice>): List<OfferPair> =
        devices.flatMapIndexed { i, a -> devices.drop(i + 1).filter { a.introducible && it.introducible }.map { OfferPair(a, it) } }
}

@StringRes
internal fun featureName(key: String): Int = when (key) {
    Neutral.SCREEN -> R.string.your_devices_feat_screen
    Neutral.CONTROL -> R.string.your_devices_feat_control
    Neutral.NOTIFICATIONS -> R.string.your_devices_feat_notifications
    Neutral.CLIPBOARD -> R.string.your_devices_feat_clipboard
    Neutral.FILES -> R.string.your_devices_feat_files
    Neutral.TERMINALS -> R.string.your_devices_feat_terminals
    Neutral.GLIDE -> R.string.your_devices_feat_glide
    Neutral.UNLOCK -> R.string.your_devices_feat_unlock
    Neutral.PHOTOS -> R.string.your_devices_feat_photos
    Neutral.CONTACTS -> R.string.your_devices_feat_contacts
    Neutral.CALLS -> R.string.your_devices_feat_calls
    Neutral.MEDIA -> R.string.your_devices_feat_media
    Neutral.DND -> R.string.your_devices_feat_dnd
    else -> R.string.your_devices_feat_keepawake
}

@Composable
fun YourDevicesScreen(devices: List<YourDevice>, onBack: () -> Unit, onOffer: (OfferPair) -> Unit, offered: String? = null) {
    val t = tokens
    SettingsColumn(stringResource(R.string.your_devices_title), onBack) {
        if (devices.isEmpty()) Column(Modifier.fillMaxWidth().padding(vertical = 48.dp, horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Icon(painterResource(R.drawable.sym_desktop_windows), contentDescription = null, tint = t.textDim, modifier = Modifier.size(48.dp))
            Text(stringResource(R.string.your_devices_empty), style = DeskLinkType.rowTitle, color = t.textDim, textAlign = TextAlign.Center)
        }
        devices.forEach { d ->
            SectionLabel(d.name)
            RowGroup {
                // State and latency chip: "Wi-Fi · 8 ms".
                val state = connectionShort(d.connection) + (d.rttMs?.let { " · " + stringResource(R.string.your_devices_ms, it) } ?: "")
                GroupRow(state, subtitle = stringResource(R.string.your_devices_allows, d.available, d.total))
                if (d.notHere.isNotEmpty()) {
                    // Greyed, with the reason (docs/ANY-TO-ANY.md 8): not hidden.
                    val names = d.notHere.map { stringResource(featureName(it)) }.joinToString(", ")
                    GroupRow(stringResource(R.string.your_devices_not_here, d.name, names), enabled = false)
                }
            }
        }
        val pairs = YourDevices.offers(devices)
        if (pairs.isNotEmpty()) {
            SectionLabel(stringResource(R.string.your_devices_introduce))
            RowGroup {
                pairs.forEach { p ->
                    GroupRow(
                        stringResource(R.string.your_devices_offer, p.a.name, p.b.name),
                        icon = R.drawable.sym_link,
                        subtitle = stringResource(R.string.your_devices_offer_why),
                        onClick = { onOffer(p) },
                    )
                }
            }
        }
        offered?.let { Text(it, style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.padding(16.dp)) }
    }
}
