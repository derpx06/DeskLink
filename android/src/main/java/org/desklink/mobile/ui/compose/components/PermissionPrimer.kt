/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import android.Manifest
import android.content.Context
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.helpers.PermissionRecovery
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.tokens

/**
 * The one table of what DeskLink tells a person before Android asks for a permission: the title, one plain reason, and a short
 * will / will-not list (three lines at most, pinned by a test). Nothing else in the app words a permission request.
 */
class PrimerSpec(
    val id: String,
    val permissions: Set<String>,
    @DrawableRes val icon: Int,
    @StringRes val name: Int,
    @StringRes val title: Int,
    @StringRes val reason: Int,
    val will: List<Int>,
    val willNot: List<Int>,
)

object PrimerTable {
    val all: List<PrimerSpec> = listOf(
        PrimerSpec("camera", setOf(Manifest.permission.CAMERA), R.drawable.sym_qr_code_scanner, R.string.primer_camera_name, R.string.primer_camera_title, R.string.primer_camera_reason,
            listOf(R.string.primer_camera_will_1, R.string.primer_camera_will_2), listOf(R.string.primer_camera_not_1)),
        PrimerSpec("notifications", setOf(Manifest.permission.POST_NOTIFICATIONS), R.drawable.sym_notifications_active, R.string.primer_notifications_name, R.string.primer_notifications_title, R.string.primer_notifications_reason,
            listOf(R.string.primer_notifications_will_1), listOf(R.string.primer_notifications_not_1)),
        PrimerSpec("microphone", setOf(Manifest.permission.RECORD_AUDIO), R.drawable.sym_mic, R.string.primer_microphone_name, R.string.primer_microphone_title, R.string.primer_microphone_reason,
            listOf(R.string.primer_microphone_will_1, R.string.primer_microphone_will_2), listOf(R.string.primer_microphone_not_1)),
        PrimerSpec("contacts", setOf(Manifest.permission.READ_CONTACTS), R.drawable.sym_person, R.string.primer_contacts_name, R.string.primer_contacts_title, R.string.primer_contacts_reason,
            listOf(R.string.primer_contacts_will_1, R.string.primer_contacts_will_2), listOf(R.string.primer_contacts_not_1)),
        PrimerSpec("calls", setOf(Manifest.permission.READ_PHONE_STATE, Manifest.permission.ANSWER_PHONE_CALLS, Manifest.permission.CALL_PHONE), R.drawable.sym_call, R.string.primer_calls_name, R.string.primer_calls_title, R.string.primer_calls_reason,
            listOf(R.string.primer_calls_will_1, R.string.primer_calls_will_2), listOf(R.string.primer_calls_not_1)),
        PrimerSpec("location", setOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION), R.drawable.sym_public, R.string.primer_location_name, R.string.primer_location_title, R.string.primer_location_reason,
            listOf(R.string.primer_location_will_1), listOf(R.string.primer_location_not_1)),
        PrimerSpec("files", setOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), R.drawable.sym_photo_library, R.string.primer_files_name, R.string.primer_files_title, R.string.primer_files_reason,
            listOf(R.string.primer_files_will_1), listOf(R.string.primer_files_not_1)),
    )

    /** The entry for a request: the first one that holds any of [permissions] (calls and location ask several at once). */
    fun forPermissions(permissions: Collection<String>): PrimerSpec? = all.firstOrNull { spec -> permissions.any { it in spec.permissions } }
}

enum class PrimerKind { NONE, SKIP, ASK, SETTINGS }

/** What happens before a request. Pure, so a test can pin every case. */
object PrimerPolicy {
    /**
     * [granted]: nothing missing, go straight on. [blocked]: Android will no longer ask (Open settings). [silenced]: "Not now" was
     * said this session. [auto]: the app is asking by itself, not because the person tapped the feature (a tap always shows it).
     */
    fun decide(known: Boolean, granted: Boolean, blocked: Boolean, silenced: Boolean, auto: Boolean): PrimerKind = when {
        !known || granted -> PrimerKind.NONE
        auto && silenced -> PrimerKind.SKIP
        blocked -> PrimerKind.SETTINGS
        else -> PrimerKind.ASK
    }
}

/** "Not now", per permission set, for this process only: never written down. */
object PrimerSession {
    private val silenced = mutableSetOf<String>()
    @Synchronized fun notNow(id: String) { silenced += id }
    @Synchronized fun isSilenced(id: String) = id in silenced
    @Synchronized fun forget(id: String) { silenced -= id }
    @Synchronized fun reset() = silenced.clear()
}

/**
 * Where every request the app makes itself passes. [PermissionRecovery.requestOrExplain] calls [request]; a [PrimerHost] in the
 * requesting activity draws the primer. A request is bound to that activity: a host in another activity never draws it, and one whose
 * activity is gone drops it. With no host in the requesting activity (a service, a test) the request goes straight on, never parked.
 */
object PrimerGate {
    class Pending(val spec: PrimerSpec, val kind: PrimerKind, val activity: android.app.Activity, val proceed: () -> Unit, val declined: () -> Unit)

    internal val pending = mutableStateOf<Pending?>(null)
    private val hosting = mutableSetOf<android.app.Activity>()

    @Synchronized internal fun register(activity: android.app.Activity) { hosting += activity }
    internal fun unregister(activity: android.app.Activity) {
        synchronized(this) { hosting -= activity }
        // A primer its activity took with it (recreation, finish) is declined: whoever asked is not left waiting for ever.
        pending.value?.takeIf { it.activity === activity }?.let { dropped -> pending.value = null; dropped.declined() }
    }
    @Synchronized internal fun hosts(activity: android.app.Activity?) = activity != null && activity in hosting

    /** Returns true when the request was started or a primer is up for it. */
    fun request(context: Context, permissions: Array<String>, auto: Boolean = false, declined: () -> Unit = {}, proceed: () -> Unit): Boolean {
        val activity = PermissionRecovery.activityOf(context)
        val spec = PrimerTable.forPermissions(permissions.asList())
        val granted = permissions.all { androidx.core.content.ContextCompat.checkSelfPermission(context, it) == android.content.pm.PackageManager.PERMISSION_GRANTED }
        if (!auto && spec != null) PrimerSession.forget(spec.id)
        // Whether Android will still ask is not guessed here: a revoke in system settings is asked again on Android 11+.
        // The blocked look comes from [showBlocked], after Android answered at once without asking.
        val kind = PrimerPolicy.decide(spec != null && hosts(activity), granted, false, spec != null && PrimerSession.isSilenced(spec.id), auto)
        when (kind) {
            PrimerKind.NONE -> proceed()
            PrimerKind.SKIP -> declined()
            // One primer at a time: a second request is declined, never allowed to replace the one the person is reading.
            else -> if (pending.value != null) { declined(); return false } else pending.value = Pending(spec!!, kind, activity!!, proceed, declined)
        }
        return kind != PrimerKind.SKIP
    }

    /** Android answered "no" at once without asking: the Open settings primer, if this activity can draw one. False when it cannot. */
    fun showBlocked(context: Context, permissions: Collection<String>, declined: () -> Unit = {}): Boolean {
        val activity = PermissionRecovery.activityOf(context)
        val spec = PrimerTable.forPermissions(permissions)
        if (spec == null || !hosts(activity) || pending.value != null) return false
        pending.value = Pending(spec, PrimerKind.SETTINGS, activity!!, {}, declined)
        return true
    }
}

/** Draws the primer of [PrimerGate] for this activity while one is pending. Put once at the root of an activity that asks. */
@Composable
fun PrimerHost() {
    val activity = PermissionRecovery.activityOf(androidx.compose.ui.platform.LocalContext.current)
    DisposableEffect(activity) {
        activity?.let(PrimerGate::register)
        onDispose { activity?.let(PrimerGate::unregister) }
    }
    val p by PrimerGate.pending
    p?.takeIf { it.activity === activity }?.let { current ->
        PermissionPrimer(
            spec = current.spec,
            blocked = current.kind == PrimerKind.SETTINGS,
            onContinue = { PrimerGate.pending.value = null; current.proceed() },
            onOpenSettings = { PrimerGate.pending.value = null; PermissionRecovery.openSettings(current.activity); current.declined() },
            onNotNow = { PrimerSession.notNow(current.spec.id); PrimerGate.pending.value = null; current.declined() },
        )
    }
}

/**
 * The primer itself: why, what DeskLink will and will not do, then Continue (which starts Android's prompt) and Not now; when Android
 * answered without asking ([blocked]) Open settings takes Continue's place. A consent dialog: its main button ignores taps for the
 * first moments and while another window covers it.
 */
@Composable
fun PermissionPrimer(spec: PrimerSpec, blocked: Boolean, onContinue: () -> Unit, onOpenSettings: () -> Unit, onNotNow: () -> Unit) {
    val t = tokens
    val armed = rememberArmed()
    val name = stringResource(spec.name)
    DeskDialog(
        onDismissRequest = onNotNow,
        title = if (blocked) stringResource(R.string.primer_blocked_title, name) else stringResource(spec.title),
        protectTouches = true,
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.Top) {
                    Icon(painterResource(spec.icon), contentDescription = null, tint = t.accentText, modifier = Modifier.size(24.dp))
                    Text(stringResource(spec.reason), modifier = Modifier.weight(1f))
                }
                if (blocked) {
                    Text(stringResource(R.string.primer_blocked_body), style = DeskLinkType.rowSummary, color = t.textDim)
                } else {
                    spec.will.forEach { PrimerLine(true, stringResource(it)) }
                    spec.willNot.forEach { PrimerLine(false, stringResource(it)) }
                }
            }
        },
        // Looks enabled from the start (a grey button reads as broken); a tap in the first moments is ignored.
        confirm = if (blocked) DialogAction(stringResource(R.string.perm_open_settings)) { if (armed) onOpenSettings() }
        else DialogAction(stringResource(R.string.primer_continue)) { if (armed) onContinue() },
        dismiss = DialogAction(stringResource(R.string.setup_not_now)) { onNotNow() },
    )
}

/** One will / will-not line: a mark the eye reads and the whole sentence the screen reader reads ("DeskLink will: ..."). */
@Composable
private fun PrimerLine(will: Boolean, text: String) {
    val t = tokens
    val spoken = stringResource(if (will) R.string.primer_will_a11y else R.string.primer_will_not_a11y, text)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 24.dp).clearAndSetSemantics { contentDescription = spoken },
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Icon(
            painterResource(if (will) R.drawable.sym_check_circle else R.drawable.sym_close),
            contentDescription = null,
            tint = if (will) t.mintText else t.textDim,
            modifier = Modifier.padding(top = 2.dp).size(20.dp),
        )
        Text(text, style = DeskLinkType.rowSummary, color = t.text, modifier = Modifier.weight(1f))
    }
}
