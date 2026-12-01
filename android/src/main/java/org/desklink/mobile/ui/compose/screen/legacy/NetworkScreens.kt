/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.legacy

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskButtonStyle
import org.desklink.mobile.ui.compose.DeskExtendedFab
import org.desklink.mobile.ui.compose.StadiumButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskScreenFrame
import org.desklink.mobile.ui.compose.components.DeskSnackbarHost
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.tokens

/** One address of the custom list and what the last check of it found (the words of the row; null while it is being checked is "Pinging…"). */
class CustomHostRow(val address: String, val status: String)

/** What typing an address into the add/edit dialog comes to: saved, or the words for the field. */
sealed interface HostCheck {
    class Ok(val host: String) : HostCheck
    object Unchanged : HostCheck
    class Bad(val message: Int) : HostCheck
}

/**
 * The rules of the add/edit dialog: [text] trimmed must be a valid address ([org.desklink.mobile.DeviceHost.isValidDeviceHost]) and not
 * already in [existing]; saving an entry being edited without a change is allowed and changes nothing.
 */
fun checkHost(text: String, existing: List<String>, editingIndex: Int): HostCheck {
    val host = text.trim()
    if (!org.desklink.mobile.DeviceHost.isValidDeviceHost(host)) return HostCheck.Bad(R.string.device_host_invalid)
    if (host in existing) return if (editingIndex >= 0 && existing[editingIndex] == host) HostCheck.Unchanged else HostCheck.Bad(R.string.device_host_duplicate)
    return HostCheck.Ok(host)
}

/** "Custom device list": the addresses typed in by hand, one flat row each (tap edits, the bin removes with an Undo), and the add button. */
@Composable
fun CustomDevicesScreen(
    rows: List<CustomHostRow>,
    snackbar: SnackbarHostState,
    onBack: () -> Unit,
    onSave: (editingIndex: Int, host: String) -> Unit,
    onDelete: (index: Int) -> Unit,
) {
    // -2 = no dialog, -1 = adding, n = editing the n-th.
    var dialog by rememberSaveable { mutableStateOf(-2) }
    DeskScreenFrame(
        title = stringResource(R.string.custom_devices_settings),
        onBack = onBack,
        overlay = {
            DeskSnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).padding(start = 16.dp, end = 16.dp, bottom = 88.dp))
            DeskExtendedFab(stringResource(R.string.add_device_dialog_title), R.drawable.sym_add, { dialog = -1 }, Modifier.align(Alignment.BottomEnd).padding(16.dp))
        },
    ) {
        if (rows.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(horizontal = 24.dp), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.custom_device_list_help), color = tokens.textDim, fontSize = 16.sp, lineHeight = 24.sp, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            }
        } else {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 96.dp)) {
                itemsIndexed(rows, key = { _, r -> r.address }) { i, row ->
                    GroupRow(
                        title = row.address,
                        subtitle = row.status,
                        plain = true,
                        onClick = { dialog = i },
                        trailing = {
                            IconButton(onClick = { onDelete(i) }, Modifier.size(48.dp)) {
                                Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.remove_named, row.address), tint = tokens.textDim)
                            }
                        },
                    )
                }
            }
        }
    }
    if (dialog != -2) {
        AddressDialog(editing = dialog, rows = rows, onSave = { onSave(dialog, it); dialog = -2 }, onCancel = { dialog = -2 })
    }
}

/** The add/edit dialog: one field, the wrong-address words under it (the dialog stays open), OK and Cancel. */
@Composable
internal fun AddressDialog(editing: Int, rows: List<CustomHostRow>, onSave: (String) -> Unit, onCancel: () -> Unit) {
    var text by rememberSaveable(editing) { mutableStateOf(rows.getOrNull(editing)?.address.orEmpty()) }
    var error by rememberSaveable(editing) { mutableStateOf<Int?>(null) }
    val existing = rows.map { it.address }
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(R.string.add_device_dialog_title),
        text = {
            DeskTextField(
                value = text,
                onValueChange = { text = it; error = null },
                label = stringResource(R.string.add_device_hint),
                singleLine = true,
                isError = error != null,
                supportingText = error?.let { stringResource(it) },
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirm = DialogAction(stringResource(R.string.ok)) {
            when (val check = checkHost(text, existing, editing)) {
                is HostCheck.Ok -> onSave(check.host)
                HostCheck.Unchanged -> onCancel()
                is HostCheck.Bad -> error = check.message
            }
        },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}

/**
 * "Trusted networks": Allow all, or only the Wi-Fi names in the list. [allowAll] changes through [onAllowAll] (the activity asks for the
 * location permission first and may refuse); a tap on a name asks to remove it; [current] is offered as "Add <name>".
 */
@Composable
fun TrustedNetworksScreen(
    allowAll: Boolean,
    networks: List<String>,
    current: String?,
    onBack: () -> Unit,
    onAllowAll: (Boolean) -> Unit,
    onAdd: (String) -> Unit,
    onRemove: (String) -> Unit,
) {
    var removing by rememberSaveable { mutableStateOf<String?>(null) }
    DeskScreenFrame(title = stringResource(R.string.trusted_networks), onBack = onBack) {
        GroupRow(stringResource(R.string.allow_all_networks_text), subtitle = stringResource(R.string.trusted_allow_all_summary), plain = true, checked = allowAll, onClick = { onAllowAll(!allowAll) })
        if (!allowAll) {
            if (networks.isEmpty()) {
                Text(
                    stringResource(R.string.empty_trusted_networks_list_text), color = tokens.textDim, style = DeskLinkType.rowSummary,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
            LazyColumn(Modifier.weight(1f)) {
                itemsIndexed(networks, key = { _, n -> n }) { _, name -> GroupRow(name, plain = true, onClick = { removing = name }, trailing = {
                    IconButton(onClick = { removing = name }, Modifier.size(48.dp)) {
                        Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.remove_named, name), tint = tokens.textDim)
                    }
                }) }
            }
            if (current != null && current !in networks) {
                StadiumButton(stringResource(R.string.add_trusted_network, current), { onAdd(current) }, Modifier.fillMaxWidth().padding(16.dp), style = DeskButtonStyle.Tonal, height = 48.dp)
            }
        }
    }
    removing?.let { name ->
        DeskDialog(
            onDismissRequest = { removing = null },
            title = stringResource(R.string.trusted_network_remove_title, name),
            confirm = DialogAction(stringResource(R.string.trusted_network_remove), destructive = true) { onRemove(name); removing = null },
            dismiss = DialogAction(stringResource(R.string.cancel)) { removing = null },
        )
    }
}


