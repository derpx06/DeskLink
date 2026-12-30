/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.ui.compose.screen.devices

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.combinedClickable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.clearAndSetSemantics
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.components.glass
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
    /** Its own kind (a tablet is drawn as a tablet), when known; else [kind] decides. */
    val type: org.desklink.mobile.DeviceType? = null,
    /** It was reset or reinstalled (a new identity answers at its address): its chip says so. */
    val reinstalled: Boolean = false,
) {
    /** The glyph for this device: its own kind's. */
    @get:androidx.annotation.DrawableRes
    val icon: Int get() = type?.toDrawableId() ?: if (kind == PeerKind.DESKTOP) R.drawable.ic_device_laptop_32dp else R.drawable.ic_device_phone_32dp
}

/** "Remove <name>?", asked once in the app's own dialog; an [away] device is only forgotten here (it is told when it next connects). */
@Composable
fun RemoveDeviceDialog(name: String, away: Boolean, onRemove: () -> Unit, onDismiss: () -> Unit) {
    org.desklink.mobile.ui.compose.components.DeskDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.remove_device_title, name),
        confirm = org.desklink.mobile.ui.compose.components.DialogAction(stringResource(R.string.remove_device_confirm), destructive = true) { onDismiss(); onRemove() },
        dismiss = org.desklink.mobile.ui.compose.components.DialogAction(stringResource(android.R.string.cancel)) { onDismiss() },
    ) {
        Text(if (away) stringResource(R.string.remove_device_body_away, name) else stringResource(R.string.remove_device_body), style = DeskLinkType.rowSummary, color = tokens.textDim)
    }
}

/** The "⋮" of a device row: one item, "Remove <name>". */
@Composable
fun RemoveDeviceMenu(name: String, onRemove: () -> Unit) {
    var open by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(false) }
    Box {
        androidx.compose.material3.IconButton(onClick = { open = true }) {
            Icon(painterResource(R.drawable.sym_more_vert), contentDescription = stringResource(R.string.remove_device_more, name), tint = tokens.textDim)
        }
        androidx.compose.material3.DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            androidx.compose.material3.DropdownMenuItem(text = { Text(stringResource(R.string.remove_device_menu, name)) }, onClick = { open = false; onRemove() })
        }
    }
}

/** "Offer to connect A and B". */
data class OfferPair(val a: YourDevice, val b: YourDevice)

object YourDevices {
    /**
     * The effective view of every feature with one peer: [negotiation] from the real handover, [report] its own grants. What only the
     * peer uses, on this device (a computer: Glide, Contacts, Calls), is left out: it works, just not from here.
     */
    fun summarise(kind: PeerKind, negotiation: Negotiation, report: PermissionReport?): Triple<Int, Int, List<String>> {
        val keys = Neutral.KEYS.filter { Compat.supported(PeerKind.PHONE, kind, it) || !Compat.supported(kind, PeerKind.PHONE, it) }
        val effective = keys.associateWith { Compat.effective(PeerKind.PHONE, kind, negotiation, it, report) }
        val notHere = effective.filterValues { it == Effective.Disabled(Neutral.NOT_SUPPORTED) }.keys.toList()
        return Triple(effective.count { it.value == Effective.Enabled }, keys.size, notHere)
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
fun YourDevicesScreen(devices: List<YourDevice>, onBack: () -> Unit, onOffer: (OfferPair) -> Unit, offered: String? = null, onRemove: ((YourDevice) -> Unit)? = null) {
    val t = tokens
    SettingsColumn(stringResource(R.string.your_devices_title), onBack) {
        if (devices.isEmpty()) Column(Modifier.fillMaxWidth().padding(vertical = 48.dp, horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Icon(painterResource(R.drawable.sym_desktop_windows), contentDescription = null, tint = t.textDim, modifier = Modifier.size(48.dp))
            Text(stringResource(R.string.your_devices_empty), style = DeskLinkType.rowTitle, color = t.textDim, textAlign = TextAlign.Center)
        }
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { devices.forEach { d -> DeviceCard(d, onRemove) } }
        val pairs = YourDevices.offers(devices)
        if (pairs.isNotEmpty()) {
            SectionLabel(stringResource(R.string.your_devices_introduce))
            org.desklink.mobile.ui.compose.screen.settings.SettingsGroup {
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

/** One paired device: a tile with its kind, the name, a state chip ("Wi-Fi · 8 ms") and how many features are ready; what it can never do sits greyed underneath, with the reason. */
@Composable
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
private fun DeviceCard(d: YourDevice, onRemove: ((YourDevice) -> Unit)? = null) {
    val t = tokens
    val shape = DeskLinkShape.group
    val live = d.connection != DeviceConnection.OFFLINE && d.connection != DeviceConnection.UNAVAILABLE
    val state = if (d.reinstalled) stringResource(R.string.device_reinstalled_chip) else connectionShort(d.connection) + (d.rttMs?.let { " \u00b7 " + stringResource(R.string.your_devices_ms, it) } ?: "")
    val removeLabel = stringResource(R.string.remove_device_menu, d.name)
    val hold = if (onRemove == null) Modifier else Modifier.combinedClickable(onLongClickLabel = removeLabel, onLongClick = { onRemove(d) }, onClick = {})
    Column(Modifier.padding(horizontal = 4.dp).fillMaxWidth().clip(shape).background(t.surface).border(1.dp, t.hairline, shape).then(hold)) {
        Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Box(Modifier.size(48.dp).background(if (live) t.accentContainer else t.fill, DeskLinkShape.card).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                Icon(painterResource(d.icon), contentDescription = null, tint = if (live) t.onAccentContainer else t.textDim, modifier = Modifier.size(26.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(d.name, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2)
                Row(Modifier.background(if (live) t.mint.copy(alpha = 0.16f) else t.fill, DeskLinkShape.stadium).padding(horizontal = 10.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(Modifier.size(8.dp).background(if (live) t.mint else t.textFaint, CircleShape))
                    Text(state, style = DeskLinkType.meta, color = if (live) t.mintText else t.textDim)
                }
                Text(stringResource(R.string.your_devices_allows, d.available, d.total), style = DeskLinkType.meta, color = t.textDim)
            }
            if (onRemove != null) RemoveDeviceMenu(d.name) { onRemove(d) }
        }
        if (d.notHere.isNotEmpty()) {
            // Greyed, with the reason (docs/ANY-TO-ANY.md 8): not hidden.
            val names = d.notHere.map { stringResource(featureName(it)) }.joinToString(", ")
            Row(Modifier.fillMaxWidth().background(t.surface2).padding(horizontal = 16.dp, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.Top) {
                Icon(painterResource(R.drawable.sym_info), contentDescription = null, tint = t.textDim, modifier = Modifier.size(18.dp))
                Text(stringResource(R.string.your_devices_not_here, d.name, names), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.weight(1f))
            }
        }
    }
}

/** The device switcher as a bottom sheet: a serif title with a mono "3 PAIRED", one row per device (tonal tile, name, features line, state chip) and a pill to pair another. */
@Composable
fun YourDevicesSheet(devices: List<YourDevice>, onPairAnother: () -> Unit, onDismiss: () -> Unit) {
    org.desklink.mobile.ui.compose.components.DeskBottomSheet(onDismiss) { YourDevicesSheetContent(devices, onPairAnother) }
}

@Composable
internal fun YourDevicesSheetContent(devices: List<YourDevice>, onPairAnother: () -> Unit) {
    val t = tokens
    Column(Modifier.fillMaxWidth().verticalScroll(androidx.compose.foundation.rememberScrollState()).navigationBarsPadding().padding(start = 20.dp, end = 20.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.SpaceBetween) {
            org.desklink.mobile.ui.compose.screen.onboarding.SerifHeadline(stringResource(R.string.your_devices_title), "", size = 30.sp)
            org.desklink.mobile.ui.compose.screen.onboarding.Eyebrow(stringResource(R.string.your_devices_paired, devices.size), Modifier.padding(bottom = 6.dp))
        }
        if (devices.isEmpty()) Text(stringResource(R.string.your_devices_empty), style = DeskLinkType.rowSummary, color = t.textDim, modifier = Modifier.padding(vertical = 16.dp))
        else {
            val shape = RoundedCornerShape(24.dp)
            Column(Modifier.fillMaxWidth().background(t.bg, shape).border(1.dp, t.hairline, shape)) {
                devices.forEachIndexed { i, d ->
                    val live = d.connection != DeviceConnection.OFFLINE && d.connection != DeviceConnection.UNAVAILABLE
                    Row(Modifier.heightIn(min = 72.dp).padding(horizontal = 16.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        Box(Modifier.size(44.dp).background(if (live) t.accentContainer else t.fill, RoundedCornerShape(15.dp)).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                            Icon(painterResource(d.icon), null, tint = if (live) t.onAccentContainer else t.textDim, modifier = Modifier.size(22.dp))
                        }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(d.name, style = DeskLinkType.rowTitle, color = t.text)
                            Text(stringResource(R.string.your_devices_allows, d.available, d.total), style = DeskLinkType.meta, color = t.textDim)
                            // The state chip under the words (trailing, it squeezed the name at a large font).
                            Row(Modifier.background(if (live) t.mint.copy(alpha = 0.16f) else t.fill, DeskLinkShape.stadium).padding(horizontal = 12.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Box(Modifier.size(8.dp).background(if (live) t.mint else t.textFaint, CircleShape))
                                Text(connectionShort(d.connection), style = DeskLinkType.meta, color = if (live) t.mintText else t.textDim)
                            }
                        }
                    }
                    if (i < devices.lastIndex) Box(Modifier.padding(start = 74.dp).fillMaxWidth().height(1.dp).background(t.hairline))
                }
            }
        }
        org.desklink.mobile.ui.compose.PrimaryButton(stringResource(R.string.home_pair_another), onPairAnother, Modifier.fillMaxWidth(), icon = R.drawable.sym_add)
    }
}

/** Home's switcher sheet in the new look: serif title with a mono "N PAIRED", one tonal-tile row per computer (name, kind and link, state chip, a check on the selected one) and a pill to pair another. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun ComputersSheetBody(
    title: String,
    computers: List<org.desklink.mobile.ui.compose.screen.home.ComputerRow>,
    selectedId: String?,
    onSelect: (String) -> Unit,
    onPairAnother: () -> Unit,
    onRemove: ((String) -> Unit)? = null,
) {
    val t = tokens
    val huge = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f
    Column(Modifier.fillMaxWidth().verticalScroll(androidx.compose.foundation.rememberScrollState()).navigationBarsPadding().padding(start = 20.dp, end = 20.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.SpaceBetween) {
            org.desklink.mobile.ui.compose.screen.onboarding.SerifHeadline(title, "", size = 30.sp)
            org.desklink.mobile.ui.compose.screen.onboarding.Eyebrow(stringResource(R.string.your_devices_paired, computers.size), Modifier.padding(bottom = 6.dp))
        }
        val shape = RoundedCornerShape(24.dp)
        Column(Modifier.fillMaxWidth().background(t.bg, shape).border(1.dp, t.hairline, shape)) {
            computers.forEachIndexed { i, c ->
                val selected = c.id == selectedId
                val live = c.connection != DeviceConnection.OFFLINE && c.connection != DeviceConnection.UNAVAILABLE
                val removeLabel = stringResource(R.string.remove_device_menu, c.name)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 72.dp)
                        .combinedClickable(
                            role = androidx.compose.ui.semantics.Role.Button,
                            onLongClickLabel = removeLabel.takeIf { onRemove != null },
                            onLongClick = onRemove?.let { remove -> { remove(c.id) } },
                        ) { onSelect(c.id) }
                        .semantics(mergeDescendants = true) { this.selected = selected }
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    // At the largest text the tile and the tick give their room to the words, so no word is split.
                    if (!huge) Box(Modifier.size(44.dp).background(if (live) t.accentContainer else t.fill, RoundedCornerShape(15.dp)).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                        Icon(painterResource(c.kind.toDrawableId()), null, tint = if (live) t.onAccentContainer else t.textDim, modifier = Modifier.size(22.dp))
                    }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        // At the largest text the tick has no column of its own: it stacks above the name instead of vanishing.
                        if (selected && huge) Icon(painterResource(R.drawable.ic_stroke_check), null, tint = t.accentText, modifier = Modifier.size(24.dp))
                        Text(c.name, style = DeskLinkType.rowTitle, color = t.text, maxLines = 2)
                        Text(stringResource(org.desklink.mobile.ui.compose.screen.home.HomeDerive.kindWord(c.kind)), style = DeskLinkType.meta, color = t.textDim)
                        Row(Modifier.background(if (live) t.mint.copy(alpha = 0.16f) else t.fill, DeskLinkShape.stadium).padding(horizontal = 12.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Box(Modifier.size(8.dp).background(if (live) t.mint else t.textFaint, CircleShape))
                            Text(connectionShort(c.connection, c.path), style = DeskLinkType.meta, color = if (live) t.mintText else t.textDim)
                        }
                    }
                    if (selected && !huge) Icon(painterResource(R.drawable.ic_stroke_check), null, tint = t.accentText, modifier = Modifier.size(24.dp))
                    if (onRemove != null) RemoveDeviceMenu(c.name) { onRemove(c.id) }
                }
                if (i < computers.lastIndex) Box(Modifier.padding(start = 74.dp).fillMaxWidth().height(1.dp).background(t.hairline))
            }
        }
        org.desklink.mobile.ui.compose.PrimaryButton(stringResource(R.string.home_pair_another), onPairAnother, Modifier.fillMaxWidth(), icon = R.drawable.sym_add)
    }
}
