/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.legacy

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.remember
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.screen.onboarding.SerifHeadline
import org.desklink.mobile.ui.compose.screenTopPadding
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind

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
    if (host in existing) return if (existing.getOrNull(editingIndex) == host) HostCheck.Unchanged else HostCheck.Bad(R.string.device_host_duplicate)
    return HostCheck.Ok(host)
}

/**
 * "Type its address": a serif headline, one field with a focus ring (mono, 20 sp), the saved addresses as pills under it (tap one to
 * edit it, the bin removes with an Undo) and a Connect pill. The checks are [checkHost]'s, as before: the words for a wrong address sit
 * under the field and nothing is saved.
 */
@Composable
fun CustomDevicesScreen(
    rows: List<CustomHostRow>,
    snackbar: SnackbarHostState,
    onBack: () -> Unit,
    onSave: (editingIndex: Int, host: String) -> Unit,
    onDelete: (index: Int) -> Unit,
) {
    val t = tokens
    // The saved address being edited (null = adding): by its words, since a delete or an Undo moves the rows.
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    var text by rememberSaveable { mutableStateOf("") }
    var error by rememberSaveable { mutableStateOf<Int?>(null) }
    var focused by remember { mutableStateOf(false) }
    val existing = rows.map { it.address }
    val connect = {
        val index = existing.indexOf(editing)
        when (val check = checkHost(text, existing, index)) {
            is HostCheck.Ok -> { onSave(index, check.host); text = ""; editing = null; error = null }
            HostCheck.Unchanged -> { text = ""; editing = null; error = null }
            is HostCheck.Bad -> error = check.message
        }
    }
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        Atmosphere()
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize().screenTopPadding().navigationBarsPadding().imePadding().padding(horizontal = 24.dp)) {
            org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_arrow_back, stringResource(R.string.ob_back), onBack, Modifier.offset(x = (-5).dp))
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Spacer(Modifier.height(4.dp))
                SerifHeadline(stringResource(R.string.type_address_title_a), stringResource(R.string.type_address_title_b), size = 48.sp)
                Text(stringResource(R.string.type_address_body), style = DeskLinkType.lede, color = t.textDim)
                // The field: a 2 dp accent ring and a soft halo while it has the keyboard.
                val shape = RoundedCornerShape(24.dp)
                val halo by androidx.compose.animation.core.animateFloatAsState(if (focused) 1f else 0f, androidx.compose.animation.core.tween(if (org.desklink.mobile.ui.compose.LocalReducedMotion.current) 0 else org.desklink.mobile.ui.compose.DeskLinkMotion.BASE), label = "halo")
                val ring = t.accent
                Box(
                    // The halo is drawn outside the field, which keeps the width of the rows and the button.
                    Modifier.padding(top = 14.dp, bottom = 6.dp).fillMaxWidth().heightIn(min = 56.dp)
                        .drawBehind {
                            if (halo > 0f) {
                                val out = 3.dp.toPx()
                                drawRoundRect(ring.copy(alpha = 0.14f * halo), androidx.compose.ui.geometry.Offset(-out, -out), androidx.compose.ui.geometry.Size(size.width + 2 * out, size.height + 2 * out), androidx.compose.ui.geometry.CornerRadius(27.dp.toPx()), androidx.compose.ui.graphics.drawscope.Stroke(6.dp.toPx()))
                            }
                        }
                        .background(t.surface, shape).border(if (focused) 2.dp else 1.dp, if (error != null) t.red else if (focused) t.accent else t.hairline, shape)
                        .padding(horizontal = 20.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    val style = TextStyle(fontFamily = MonoFamily, fontSize = 20.sp, fontWeight = FontWeight.Medium, color = t.text)
                    val hint = stringResource(R.string.add_device_hint)
                    BasicTextField(
                        value = text, onValueChange = { text = it; error = null }, singleLine = true, textStyle = style,
                        cursorBrush = SolidColor(t.accent),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { connect() }),
                        modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).onFocusChanged { focused = it.isFocused }.semantics { contentDescription = hint },
                        decorationBox = { inner ->
                            Box(Modifier.heightIn(min = 56.dp), contentAlignment = Alignment.CenterStart) {
                                if (text.isEmpty()) Text(hint, style = style.copy(color = t.textDim))
                                inner()
                            }
                        },
                    )
                }
                error?.let { Text(stringResource(it), style = DeskLinkType.meta, color = t.red, modifier = Modifier.padding(horizontal = 4.dp)) }
                // Saved addresses: tap to edit, the bin removes.
                rows.forEachIndexed { i, row ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(24.dp)).background(if (row.address == editing) t.accentContainer else t.surface).border(1.dp, t.hairline, RoundedCornerShape(24.dp))
                            .clickable(role = Role.Button) { editing = row.address; text = row.address; error = null }.padding(start = 20.dp, end = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                            Text(row.address, style = TextStyle(fontFamily = MonoFamily, fontSize = 14.sp, color = t.text))
                            Text(row.status, style = DeskLinkType.meta, color = t.textDim)
                        }
                        IconButton(onClick = { onDelete(i) }, Modifier.size(48.dp)) {
                            Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.remove_named, row.address), tint = t.textDim)
                        }
                    }
                }
            }
            Box(Modifier.fillMaxWidth().padding(vertical = 16.dp)) {
                PrimaryButton(stringResource(R.string.type_address_connect), connect, Modifier.fillMaxWidth(), enabled = text.isNotBlank())
                DeskSnackbarHost(snackbar, Modifier.align(Alignment.TopCenter).offset(y = (-72).dp))
            }
        }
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
    onLocationSettings: () -> Unit = {},
) {
    var removing by rememberSaveable { mutableStateOf<String?>(null) }
    org.desklink.mobile.ui.compose.screen.settings.SettingsFrame(title = stringResource(R.string.trusted_networks), onBack = onBack) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            org.desklink.mobile.ui.compose.screen.settings.SettingsGroup {
                GroupRow(stringResource(R.string.allow_all_networks_text), subtitle = stringResource(R.string.trusted_allow_all_summary), checked = allowAll, onClick = { onAllowAll(!allowAll) })
            }
            if (!allowAll) {
                if (networks.isEmpty()) {
                    Text(
                        stringResource(R.string.empty_trusted_networks_list_text), color = tokens.textDim, style = DeskLinkType.rowSummary,
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 4.dp),
                    )
                } else org.desklink.mobile.ui.compose.screen.settings.SettingsGroup {
                    networks.forEach { name ->
                        GroupRow(name, onClick = { removing = name }, trailing = {
                            IconButton(onClick = { removing = name }, Modifier.size(48.dp)) {
                                Icon(painterResource(R.drawable.sym_delete), contentDescription = stringResource(R.string.remove_named, name), tint = tokens.textDim)
                            }
                        })
                    }
                }
                if (current != null && current !in networks) {
                    StadiumButton(stringResource(R.string.add_trusted_network, current), { onAdd(current) }, Modifier.fillMaxWidth(), style = DeskButtonStyle.Tonal, height = 48.dp)
                }
                // No name: not on Wi-Fi, or Location is off (Android hides the name then). Said, with the way to fix it.
                if (current == null) {
                    Text(
                        stringResource(R.string.trusted_networks_no_name), color = tokens.textDim, style = DeskLinkType.rowSummary,
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                    )
                    StadiumButton(stringResource(R.string.trusted_networks_location), onLocationSettings, Modifier.fillMaxWidth(), style = DeskButtonStyle.Tonal, height = 48.dp)
                }
                // Android 10+ gives the Wi-Fi name only to an app on screen.
                if (android.os.Build.VERSION.SDK_INT >= 29) Text(
                    stringResource(R.string.trusted_networks_closed), color = tokens.textDim, style = DeskLinkType.rowSummary,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                )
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


