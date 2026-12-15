/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.deskunlock

import org.desklink.mobile.ui.compose.components.DeskToast
import android.content.Context
import org.desklink.mobile.helpers.DeskNames
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.activity.compose.setContent
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.ui.BiometricResult
import org.desklink.mobile.ui.Biometrics
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.tokens

/**
 * "Unlock arch-desk?": a sheet over whatever is on screen, then the system's biometric or
 * screen-lock prompt. Only its success approves the desk's nonce; anything else leaves the desk
 * locked (the nonce expires there).
 */
class UnlockActivity : AppCompatActivity() {
    // A second desk asking while the sheet is up arrives in onNewIntent: the sheet follows the newest ask.
    private var deviceIdState by androidx.compose.runtime.mutableStateOf("")
    private val deviceId get() = deviceIdState
    private val plugin get() = DeskLinkApplication.getInstance().getDevicePlugin(deviceId, DeskUnlockPlugin::class.java)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        deviceIdState = intent.getStringExtra(EXTRA_DEVICE_ID).orEmpty()
        // Over the lock screen too: the desk's button is pressed with this phone in a pocket.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        }
        if (plugin?.offer == null) {
            finish()
            return
        }
        // Back is "Not me": the desk stays locked.
        onBackPressedDispatcher.addCallback(this, object : androidx.activity.OnBackPressedCallback(true) {
            override fun handleOnBackPressed() = decline()
        })
        setContent {
            DeskLinkTheme(this) {
                val offer = plugin?.offer
                // The offer is gone (spent, declined, replaced by nothing) or past its fresh time: the sheet leaves by itself.
                androidx.compose.runtime.LaunchedEffect(offer) {
                    if (offer == null) { finish(); return@LaunchedEffect }
                    val left = UnlockOffer.FRESH_MS - (android.os.SystemClock.elapsedRealtime() - offer.receivedAt)
                    kotlinx.coroutines.delay(left.coerceAtLeast(0))
                    plugin?.decline()
                    finish()
                }
                if (offer != null) UnlockSheet(DeskNames.of(deviceId), offer.reason, onUnlock = ::authenticate, onDecline = ::decline)
            }
        }
        if (savedInstanceState == null) authenticate()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        deviceIdState = intent.getStringExtra(EXTRA_DEVICE_ID).orEmpty()
        authenticate()
    }

    /** A prompt is up: a second offer arriving meanwhile (singleTop) must not stack another over it (UNLOCK-8a). */
    private var prompting = false

    private fun authenticate() {
        val desk = DeskNames.of(deviceId)
        if (!Biometrics.available(this, Biometrics.STRONG_OR_CREDENTIAL)) {
            // No screen lock at all: nothing proves it is the owner holding the phone. Said, and the sheet goes: its button could never work (UNLOCK-8b).
            DeskToast.system(this, R.string.unlock_no_screen_lock, true)
            plugin?.decline()
            finish()
            return
        }
        if (prompting) return
        prompting = true
        // The desk this prompt names: a second desk's ask arriving meanwhile moves [deviceId] (onNewIntent), and the person's
        // fingerprint must approve the one the prompt said, never the newer one.
        val askedBy = deviceId
        Biometrics.prompt(this, getString(R.string.unlock_title, desk), getString(R.string.unlock_prompt_subtitle), Biometrics.STRONG_OR_CREDENTIAL, negative = null) { result ->
            prompting = false
            when (result) {
                is BiometricResult.Succeeded -> {
                    val sent = DeskLinkApplication.getInstance().getDevicePlugin(askedBy, DeskUnlockPlugin::class.java)?.approve() == true
                    if (!sent) DeskToast.system(this, R.string.unlock_expired, true)
                    finish()
                }
                BiometricResult.Cancelled -> Unit // the sheet stays: Touch to unlock, or Not me
                is BiometricResult.Failed -> DeskToast.show(this, result.message, true)
            }
        }
    }

    private fun decline() {
        plugin?.decline()
        finish()
    }


    companion object {
        private const val EXTRA_DEVICE_ID = "deviceId"

        fun intent(context: Context, deviceId: String): Intent =
            Intent(context, UnlockActivity::class.java).putExtra(EXTRA_DEVICE_ID, deviceId)
    }
}

/** The sheet over whatever is on screen: the desk's name, why it asks, the fingerprint button and a coral "Not me". Tapping outside is "Not me" too. */
@Composable
internal fun UnlockSheet(desk: String, reason: String, onUnlock: () -> Unit, onDecline: () -> Unit) {
    val t = tokens
    // A tap on the dim page is "Not me" too, but it is not a control of its own: "Not me" below and Back already say so to a screen reader.
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.32f)).pointerInput(Unit) { detectTapGestures { onDecline() } }) {
        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .widthIn(max = 560.dp)
                .fillMaxWidth()
                .background(t.surface2, org.desklink.mobile.ui.compose.DeskLinkShape.sheet)
                // A tap on the sheet itself is not a tap on the dim page.
                .pointerInput(Unit) { detectTapGestures { } }
                .navigationBarsPadding()
                // Scrolls: at a large font or sideways the fingerprint button and Not me stay reachable.
                .verticalScroll(androidx.compose.foundation.rememberScrollState())
                .padding(start = 24.dp, end = 24.dp, top = 12.dp, bottom = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(Modifier.size(32.dp, 4.dp).background(t.hairlineStrong, androidx.compose.foundation.shape.RoundedCornerShape(2.dp)))
            Text(
                stringResource(R.string.unlock_title, desk),
                style = org.desklink.mobile.ui.compose.DeskLinkType.sheetTitle,
                lineHeight = 30.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 8.dp).semantics { heading() },
            )
            Text(
                stringResource(if (reason == UnlockOffer.REASON_BUTTON) R.string.unlock_body_button else R.string.unlock_body_phone),
                style = org.desklink.mobile.ui.compose.DeskLinkType.lead,
                lineHeight = 21.sp,
                color = t.textDim,
                textAlign = TextAlign.Center,
            )
            Box(
                Modifier
                    .padding(top = 6.dp)
                    .size(76.dp)
                    .background(t.accentContainer, CircleShape)
                    .clickable(role = Role.Button, onClickLabel = stringResource(R.string.unlock_touch), onClick = onUnlock),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(R.drawable.sym_fingerprint), contentDescription = stringResource(R.string.unlock_touch), tint = t.onAccentContainer, modifier = Modifier.size(36.dp))
            }
            Text(stringResource(R.string.unlock_touch), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim, modifier = Modifier.clearAndSetSemantics { })
            Box(Modifier.heightIn(min = 48.dp).clickable(role = Role.Button, onClick = onDecline), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.unlock_decline), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = t.red, modifier = Modifier.padding(horizontal = 12.dp))
            }
        }
    }
}
