/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.audio

import org.desklink.mobile.ui.compose.components.DeskToast
import android.Manifest
import org.desklink.mobile.helpers.DeskNames
import android.media.projection.MediaProjectionManager
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.Text
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.rememberArmed
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R

/**
 * "<desk> wants to hear this phone's microphone / sound": asked on screen the first time per desk
 * (remembered), then Android's own microphone permission and, for phone sound, its capture prompt.
 * Visible, so it may start [PhoneAudioService].
 */
class PhoneAudioActivity : AppCompatActivity() {
    private lateinit var deviceId: String
    private lateinit var request: PhoneAudio.Pending

    private val micPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) proceed()
        else if (!org.desklink.mobile.helpers.PermissionRecovery.onResult(this, false, declined = { deny("permission") }) ||
            org.desklink.mobile.ui.compose.components.PrimerGate.pending.value == null // sent to settings with no primer: nobody calls declined
        ) deny("permission")
    }

    private val projection = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val data = result.data
        if (result.resultCode == RESULT_OK && data != null) {
            if (!PhoneAudioService.startSound(this, deviceId, result.resultCode, data)) return@registerForActivityResult deny("unavailable")
            finish()
        } else {
            deny("declined")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        deviceId = intent.getStringExtra(EXTRA_DEVICE) ?: return finish()
        PhoneAudio.clearAsk(this, deviceId)
        // Recreated after the question was gone (the process was rebuilt): the computer is told rather than left waiting.
        request = PhoneAudio.pending?.takeIf { it.deviceId == deviceId } ?: run {
            if (savedInstanceState != null && PhoneAudio.sendingTo == null) DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)?.denyAudio("unavailable")
            return finish()
        }
        PhoneAudio.opened = true
        // One composition: the permission primer (when one is up) and, once asked, the consent dialog. A second setContent would dispose PrimerHost.
        setContent {
            DeskLinkTheme(this) {
                org.desklink.mobile.ui.compose.components.PrimerHost()
                consent.value?.invoke()
            }
        }
        PhoneAudio.screen = { runOnUiThread { finish() } }
        // Rotated or recreated after the person answered: that answer is already being acted on.
        if (savedInstanceState?.getBoolean(STATE_ANSWERED) == true) return
        val remembers = PhoneAudio.remembersAnswer(request.source)
        // Started here ("Play this phone's sound on <desk>"), or phone sound opened from the heads-up that named the computer:
        // that tap was the yes, and Android still asks before any sound is taken. The microphone keeps its own question.
        val saidYes = request.offered || (request.source == "system" && intent.getBooleanExtra(EXTRA_TAPPED, false))
        if (saidYes || (remembers && PhoneAudio.consented(this, deviceId))) { answered = true; PhoneAudio.answered = true; return allowed() }
        val desk = DeskNames.of(deviceId)
        val mic = request.source == "mic"
        val title = getString(if (mic) R.string.audio_consent_mic else R.string.audio_consent_sound, desk)
        val message = getString(if (mic) R.string.audio_consent_mic_text else R.string.audio_consent_sound_text, desk)
        consent.value = @androidx.compose.runtime.Composable {
            run {
                // Allow is dead for a moment and while another window covers the dialog: it opens the microphone or the screen capture.
                val armed = rememberArmed()
                DeskDialog(
                    onDismissRequest = { deny("declined") },
                    title = title,
                    protectTouches = true,
                    text = { Text(message) },
                    confirm = DialogAction(getString(R.string.audio_allow), enabled = armed) {
                        answered = true
                        PhoneAudio.answered = true
                        if (remembers) PhoneAudio.rememberConsent(this@PhoneAudioActivity, deviceId)
                        allowed()
                    },
                    dismiss = DialogAction(getString(R.string.audio_deny)) { deny("declined") },
                )
            }
        }
    }

    private var answered = false
    private val consent = androidx.compose.runtime.mutableStateOf<(@androidx.compose.runtime.Composable () -> Unit)?>(null)

    override fun onDestroy() {
        PhoneAudio.screen = null
        super.onDestroy()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(STATE_ANSWERED, answered || (::request.isInitialized && PhoneAudio.remembersAnswer(request.source) && PhoneAudio.consented(this, deviceId)))
    }

    /** Playback capture is an AudioRecord too: both sources need RECORD_AUDIO. */
    private fun allowed() {
        if (!PhoneAudio.hasMicPermission(this)) {
            org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(this, arrayOf(Manifest.permission.RECORD_AUDIO), onDeclined = { deny("permission") }) { micPermission.launch(Manifest.permission.RECORD_AUDIO) }
        } else proceed()
    }

    private fun proceed() {
        PhoneAudio.pending = null
        // Another computer is being heard: this answer must not reach the running service, which carries that one.
        if (PhoneAudio.busyWith(PhoneAudio.sendingTo, deviceId)) return deny("busy")
        if (request.source == "mic") {
            // Android 14+ refuses a microphone service the moment this window is no longer in front.
            if (!PhoneAudioService.startMic(this, deviceId)) return deny("unavailable")
            finish()
            return
        }
        // Phone sound while the screen is shared reuses that projection: no second prompt.
        val coordinator = DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)
        if (coordinator?.startAudioSendingWithScreen() == true) return finish()
        val manager = ContextCompat.getSystemService(this, MediaProjectionManager::class.java) ?: return deny("unsupported")
        projection.launch(
            if (android.os.Build.VERSION.SDK_INT >= 34) manager.createScreenCaptureIntent(android.media.projection.MediaProjectionConfig.createConfigForDefaultDisplay())
            else manager.createScreenCaptureIntent(),
        )
    }

    private fun deny(reason: String) {
        // Plain words here too: the person who just saw a screen close should know why nothing is playing.
        PhoneAudio.reasonText(this, reason)?.let { DeskToast.system(this, it, true) }
        PhoneAudio.pending = null
        DeskLinkApplication.getInstance().webRtcCoordinator(deviceId)?.denyAudio(reason)
        finish()
    }

    companion object {
        const val EXTRA_DEVICE = "deviceId"
        const val EXTRA_TAPPED = "tapped"
        private const val STATE_ANSWERED = "answered"
    }
}
