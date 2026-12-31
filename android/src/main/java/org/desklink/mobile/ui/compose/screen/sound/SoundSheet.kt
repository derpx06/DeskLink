/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.sound

import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.plugins.audio.PhoneAudio
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.screen.settings.DeskSoundVolume
import org.desklink.mobile.ui.compose.screen.settings.SettingsGroup
import org.desklink.mobile.ui.compose.tokens

/** Home's Sound tile: every sound the two can share, each one switch away, and calls over Bluetooth. */
@Composable
fun SoundSheet(deviceId: String, name: String, ready: Boolean, desk: Boolean, mic: Boolean = true, onDismiss: () -> Unit) {
    DeskBottomSheet(onDismiss) { SoundSheetContent(deviceId, name, ready, desk, mic) }
}

/** The sheet's own content (a screenshot test draws it without the window a sheet lives in). */
@Composable
internal fun SoundSheetContent(deviceId: String, name: String, ready: Boolean, desk: Boolean, mic: Boolean = true) {
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(horizontal = 16.dp).padding(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            stringResource(R.string.sound_with, name), style = DeskLinkType.screenTitle, color = tokens.text,
            modifier = Modifier.padding(horizontal = 8.dp).semantics { heading() },
        )
        SettingsGroup { SoundRows(deviceId, name, ready, desk, named = false, mic = mic) }
        if (desk && org.desklink.mobile.plugins.telephony.TelephonyPlugin.canCall(LocalContext.current)) SettingsGroup { CallsHereRow() }
    }
}

/** "Play its sound here" and its tap: the one state every switch for it shows (the sheet, Settings, the screen view). Playing, or chosen: a refusal or a stop at the computer takes the choice back. */
@Composable
internal fun deskSoundSwitch(deviceId: String, name: String): Pair<Boolean, () -> Unit> {
    val context = LocalContext.current
    val on = PhoneAudio.hearingFrom == deviceId || PhoneAudio.playDeskSound(context, deviceId)
    return on to { playDesk(context, deviceId, name, !on) }
}

/**
 * The switches: the computer's sound here, this phone's there, this phone as its microphone. They show what really happens.
 * [named]: the rows name the computer (Settings, searched); the sheet's title already does. [mic] false: the computer says it cannot
 * use this phone's microphone, so that row is dimmed and says so.
 */
@Composable
internal fun SoundRows(deviceId: String, name: String, ready: Boolean, desk: Boolean, named: Boolean = true, mic: Boolean = true) {
    val context = LocalContext.current
    val hearing = PhoneAudio.hearingFrom == deviceId
    val (hear, toggleHear) = deskSoundSwitch(deviceId, name)
    GroupRow(
        stringResource(if (named) R.string.settings_desk_sound else R.string.sound_its_here, name),
        icon = R.drawable.sym_volume_up,
        subtitle = stringResource(if (hearing) R.string.sound_live_here else R.string.sound_its_here_summary),
        checked = hear,
        onClick = toggleHear,
    )
    if (hear) {
        DeskSoundVolume(remember(deviceId) { PhoneAudio.volume(context, deviceId) }) { percent ->
            PhoneAudio.setVolume(context, deviceId, percent)
            DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)?.setDeskSoundVolume(percent)
        }
    }
    // Only a computer plays a phone's sound: another phone hears it with a shared screen.
    if (!desk) return
    for (source in listOf("system", "mic")) {
        val sound = source == "system"
        val live = PhoneAudio.sendingTo == deviceId && PhoneAudio.sendingSource == source
        val on = live || PhoneAudio.offer?.let { it.deviceId == deviceId && it.source == source } == true
        val can = if (sound) Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q else mic
        GroupRow(
            stringResource(
                when {
                    named -> if (sound) R.string.sound_phone_there else R.string.sound_phone_mic
                    else -> if (sound) R.string.sound_this_there else R.string.sound_its_mic
                },
                name,
            ),
            icon = if (sound) R.drawable.sym_music_note else R.drawable.sym_mic,
            subtitle = when {
                !can -> stringResource(if (sound) R.string.audio_unsupported else R.string.cant_mic)
                live -> stringResource(R.string.sound_live_there, name)
                else -> stringResource(if (sound) R.string.sound_phone_there_summary else R.string.sound_phone_mic_summary)
            },
            checked = on,
            enabled = can,
            onClick = { send(context, deviceId, name, source, !on) },
        )
    }
}

/** Calls: Android never lets an app carry a call's sound, Bluetooth does (the computer is the phone's hands-free kit). */
@Composable
internal fun CallsHereRow() {
    val context = LocalContext.current
    val noPage = stringResource(R.string.sound_no_bluetooth_page)
    GroupRow(
        stringResource(R.string.sound_calls_there),
        icon = R.drawable.sym_call,
        subtitle = stringResource(R.string.sound_calls_there_summary),
        chevron = true,
        onClick = {
            runCatching { context.startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                .onFailure { DeskToast.show(context, noPage, true) }
        },
    )
}

/** "Play <desk>'s sound here": remembered, and asked for (or stopped) on the live link now. */
internal fun playDesk(context: Context, deviceId: String, name: String, on: Boolean) {
    PhoneAudio.setPlayDeskSound(context, deviceId, on)
    val link = DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)
    if (!on) { link?.stopDeskSound(); return }
    // One of the two at a time: both would send each other's sound round and round.
    if (PhoneAudio.sendingTo == deviceId && PhoneAudio.sendingSource == "system") link?.stopAudioSending("stopped", notifyPeer = true)
    if (link?.requestDeskSound() != true) DeskToast.show(context, context.getString(R.string.sound_when_connected, name), true)
}

private fun send(context: Context, deviceId: String, name: String, source: String, on: Boolean) {
    val link = DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)
    if (!on) {
        if (PhoneAudio.offer?.source == source) PhoneAudio.offer = null
        // Not the other one's sound: a microphone offer taken back leaves this phone's sound playing there.
        if (PhoneAudio.sendingSource == null || PhoneAudio.sendingSource == source) link?.stopAudioSending("stopped", notifyPeer = true)
        return
    }
    if (source == "system" && (PhoneAudio.hearingFrom == deviceId || PhoneAudio.playDeskSound(context, deviceId))) {
        PhoneAudio.setPlayDeskSound(context, deviceId, false)
        link?.stopDeskSound()
    }
    if (link?.offerSound(source) != true) DeskToast.show(context, context.getString(R.string.sound_not_connected, name), true)
}
