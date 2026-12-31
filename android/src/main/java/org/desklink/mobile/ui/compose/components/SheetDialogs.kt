/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.draw.clip
import org.desklink.mobile.ui.compose.DeskLinkShape
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.StadiumButton
import org.desklink.mobile.ui.compose.DeskButtonStyle
import org.desklink.mobile.ui.compose.tokens

/*
 * The small dialogs of the pairing, setup and share flows, each a plain composable over [DeskDialog] so a test can click its
 * buttons and a screenshot can draw it. A confirm that unpairs or replaces is the coral one and never the default focus.
 */

/** "Unpair arch-desk?": nothing is removed before the coral Unpair; Cancel and back keep the pairing. */
@Composable
fun UnpairDialog(deskName: String, onUnpair: () -> Unit, onDismiss: () -> Unit) {
    DeskDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.device_unpair_title, deskName),
        text = { Text(stringResource(R.string.device_unpair_message)) },
        confirm = DialogAction(stringResource(R.string.device_menu_unpair), destructive = true) { onUnpair() },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onDismiss() },
    )
}

/** A scanned code that would replace the pairing with [deskName]: the coral confirm replaces, Cancel leaves it as it was. */
@Composable
fun ReplacePairingDialog(deskName: String, onReplace: () -> Unit, onCancel: () -> Unit) {
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(R.string.qr_replace_pairing_title, deskName),
        text = { Text(stringResource(R.string.qr_replace_pairing_message)) },
        confirm = DialogAction(stringResource(R.string.qr_replace_pairing_confirm), destructive = true) { onReplace() },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}

/**
 * The first share: what DeskLink should share with [deskName]. Two unticked boxes (nothing is shared until the person says so);
 * Done hands both answers over, back or a tap outside hands nothing ([onDone] is not called).
 */
@Composable
fun FirstShareDialog(deskName: String, onDone: (clipboard: Boolean, notifications: Boolean) -> Unit, onDismiss: () -> Unit) {
    val t = tokens
    var clipboard by rememberSaveable { mutableStateOf(false) }
    var notifications by rememberSaveable { mutableStateOf(false) }
    DeskDialog(
        onDismissRequest = onDismiss,
        title = stringResource(R.string.first_share_title, deskName),
        text = {
            Column {
                Text(stringResource(R.string.first_share_body, deskName))
                ShareCheck(clipboard, stringResource(R.string.first_share_clipboard), Modifier.padding(top = 8.dp)) { clipboard = it }
                ShareCheck(notifications, stringResource(R.string.first_share_notifications, deskName)) { notifications = it }
                Text(stringResource(R.string.first_share_later), Modifier.padding(top = 4.dp), style = DeskLinkType.rowSummary, color = t.textDim)
            }
        },
        confirm = DialogAction(stringResource(R.string.first_share_done)) { onDone(clipboard, notifications) },
    )
}

@Composable
private fun ShareCheck(checked: Boolean, label: String, modifier: Modifier = Modifier, onChange: (Boolean) -> Unit) {
    val haptics = rememberDeskHaptics()
    Row(
        modifier.fillMaxWidth().heightIn(min = 56.dp).clip(DeskLinkShape.small).toggleable(value = checked, role = Role.Checkbox, onValueChange = { haptics.toggle(it); onChange(it) }),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Checkbox(checked = checked, onCheckedChange = null)
        Text(label, style = DeskLinkType.rowSummary, color = tokens.text, modifier = Modifier.weight(1f).padding(vertical = 8.dp))
    }
}

/**
 * Before Android's Accessibility page: what the service can see and do, in the owner's honest words (payment apps may refuse to
 * run while it is on; DeskLink turns it off when it is not in use). Agree goes on; No thanks and back go nowhere.
 */
@Composable
fun AccessibilityDisclosureDialog(onAgree: () -> Unit, onDeny: () -> Unit) {
    // A consent dialog: Agree records consent and opens Accessibility settings, so it is dead for the first moments and while another
    // window covers the dialog. No thanks is never gated.
    val armed = rememberArmed()
    DeskDialog(
        onDismissRequest = onDeny,
        title = stringResource(R.string.accessibility_disclosure_title),
        protectTouches = true,
        text = { Text(stringResource(R.string.accessibility_disclosure_body)) },
        confirm = DialogAction(stringResource(R.string.accessibility_disclosure_agree), enabled = armed) { onAgree() },
        dismiss = DialogAction(stringResource(R.string.accessibility_disclosure_deny)) { onDeny() },
    )
}

/** Screenshots draw dialogs as they look once armed: true makes [rememberArmed] arm at once (tests of the delay leave it false). */
val LocalNoTapDelay = androidx.compose.runtime.compositionLocalOf { false }

/** How long a dialog that sends on a tap ignores taps after it appears (a tap placed under it by a caller). */
const val SEND_TAP_DELAY_MS = 400L

/** True once [SEND_TAP_DELAY_MS] has passed since this composition began: the Send buttons are dead until then. */
@Composable
fun rememberArmed(delayMs: Long = SEND_TAP_DELAY_MS): Boolean {
    var armed by remember { mutableStateOf(false) }
    val wait = if (LocalNoTapDelay.current) 0L else delayMs
    LaunchedEffect(Unit) { delay(wait); armed = true }
    return armed
}

/**
 * "Send to arch-desk?" with exactly what is sent ([what], scrollable), Send and Cancel. Nothing leaves before Send; Send is dead
 * for the first moments and while another window covers the dialog ([armed], and the dialog's own touch filter).
 */
@Composable
fun ConfirmSendDialog(deskName: String, what: String, armed: Boolean, onSend: () -> Unit, onCancel: () -> Unit) {
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(R.string.share_confirm_title, deskName),
        protectTouches = true,
        text = { Text(what) },
        confirm = DialogAction(stringResource(R.string.share_confirm_send), enabled = armed) { onSend() },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}

/** "Send to which computer?": the whole [what] on top, one button per computer; Cancel and back send nothing. */
@Composable
fun PickComputerDialog(what: String, computers: List<String>, armed: Boolean, onPick: (Int) -> Unit, onCancel: () -> Unit) {
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(R.string.send_selected_pick),
        protectTouches = true,
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(what, Modifier.heightIn(max = 200.dp).verticalScroll(rememberScrollState()))
                computers.forEachIndexed { i, name ->
                    StadiumButton(name, { onPick(i) }, Modifier.fillMaxWidth(), style = DeskButtonStyle.Tonal, height = 48.dp, enabled = armed)
                }
            }
        },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}

/**
 * Connecting, verifying, then paired, over the scan screen: a spinner (a check once paired) and one sentence the screen reader
 * says as it changes. Only Cancel leaves it; back and a tap outside do nothing, so a pairing is never dropped by accident.
 */
@Composable
fun PairingProgressDialog(label: String, paired: Boolean, onCancel: () -> Unit) {
    DeskDialog(
        onDismissRequest = {},
        text = {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                modifier = Modifier.semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
            ) {
                if (paired) {
                    androidx.compose.material3.Icon(androidx.compose.ui.res.painterResource(R.drawable.sym_check_circle), contentDescription = null, tint = tokens.mintText)
                } else {
                    androidx.compose.material3.CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.5.dp, color = tokens.accent)
                }
                Text(label, Modifier.weight(1f))
            }
        },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}

/**
 * "Share contacts with arch-desk?": what is shared, then Share (Android asks for the permission next) or Cancel. The Share button
 * is dead for the first moments and while another window covers the dialog, like every dialog that starts something on a tap.
 */
@Composable
fun ShareContactsDialog(deskName: String, onShare: () -> Unit, onCancel: () -> Unit) {
    val armed = rememberArmed()
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(R.string.contacts_share_title, deskName),
        protectTouches = true,
        text = { Text(stringResource(R.string.contacts_share_text, deskName)) },
        confirm = DialogAction(stringResource(R.string.contacts_share_confirm), enabled = armed) { onShare() },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}

/** "Encryption": both fingerprints and the protocol version, selectable so they can be compared; OK closes. */
@Composable
fun EncryptionDialog(text: String, onClose: () -> Unit) {
    DeskDialog(
        onDismissRequest = onClose,
        title = stringResource(R.string.device_encryption),
        text = { androidx.compose.foundation.text.selection.SelectionContainer { Text(text) } },
        confirm = DialogAction(stringResource(R.string.ok)) { onClose() },
    )
}

/** "Add a Quick Settings tile": one button per tile; Cancel and back add nothing. */
@Composable
fun TilePickerDialog(tiles: List<String>, onPick: (Int) -> Unit, onCancel: () -> Unit) {
    val armed = rememberArmed()
    DeskDialog(
        onDismissRequest = onCancel,
        title = stringResource(R.string.surfaces_add_tiles),
        protectTouches = true,
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                tiles.forEachIndexed { i, name -> StadiumButton(name, { onPick(i) }, Modifier.fillMaxWidth(), style = DeskButtonStyle.Tonal, height = 48.dp, enabled = armed) }
            }
        },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onCancel() },
    )
}
