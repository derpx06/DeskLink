/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.tokens

/**
 * Fix on a computer's `fix.request` (the notification's Fix, or a body tap and then Fix here): opens the ONE page or prompt of
 * [FixTargets] for the named fix, where the person changes it. A per-desk switch goes through [org.desklink.mobile.plugins.desksettings.AskConsentActivity].
 * A tap on the notification body, and any fix that must be confirmed in the app, first show who asks for what with Fix and Not now.
 * Nothing is changed by this screen: the settings page or Android's own prompt does it.
 */
class FixActivity : ComponentActivity() {
    private var deskId: String? = null
    private var away = false
    private var awayPaused = false

    private val request = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        away = false // the answer is here: onResume must not end this screen under the Open settings offer
        if (!org.desklink.mobile.helpers.PermissionRecovery.onResult(this, it.values.any { granted -> granted }, declined = ::done)) done()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val desk = intent.getStringExtra(FixPrompts.EXTRA_DESK)
        val fix = Health.Fix.of(intent.getStringExtra(FixPrompts.EXTRA_FIX))
        val feature = intent.getStringExtra(FixPrompts.EXTRA_FEATURE)
        val id = intent.getStringExtra(FixPrompts.EXTRA_ID)
        val device = desk?.let { runCatching { DeskLinkApplication.getInstance().getDevice(it) }.getOrNull() }
        val plan = fix?.let(FixTargets::plan)
        if (fix == null || plan == null || feature == null || id == null || device == null || !device.isPaired) return finish()
        deskId = desk
        away = savedInstanceState?.getBoolean(STATE_AWAY) ?: false
        awayPaused = away
        // Straight to the page only from the Fix button, and never for a fix that must be confirmed here.
        val confirm = !(intent.getBooleanExtra(FixPrompts.EXTRA_NOW, false) && !FixTargets.sensitive(fix))
        val title = getString(R.string.ask_prompt, device.name, fix.words)
        setContent {
            DeskLinkTheme(this) {
                FixContent(title, confirm, onFix = { act(fix, plan) }, onNotNow = {
                    // A problem found here has no asker to tell; an ask is answered `declined` in the next report.
                    if (!intent.getBooleanExtra(FixPrompts.EXTRA_LOCAL, false)) FixPrompts.notNow(this, desk, feature, id, intent.getLongExtra(FixPrompts.EXTRA_NONCE, 0))
                    finish()
                })
                org.desklink.mobile.ui.compose.components.PrimerHost()
            }
        }
        if (savedInstanceState != null || confirm) return
        act(fix, plan)
    }

    private fun act(fix: Health.Fix, plan: FixTargets.Plan) {
        val desk = deskId ?: return
        FixPrompts.forget(this, desk, intent.getStringExtra(FixPrompts.EXTRA_FEATURE).orEmpty(), intent.getStringExtra(FixPrompts.EXTRA_ID).orEmpty())
        if (plan.target == FixTargets.Target.SWITCH) {
            // The same consent screen as a settings ask: the switch for that desk, then Android's part.
            startActivity(Asks.allowIntent(this, desk, plan.feature!!.key))
            return finish()
        }
        if (FixTargets.run(this, plan, ::done, request::launch)) away = true else done()
    }

    override fun onResume() {
        super.onResume()
        // Back from the page or prompt: whatever the person chose there, the computer hears it.
        if (away && awayPaused && !isFinishing) {
            away = false
            window.decorView.post { done() }
        }
    }

    override fun onPause() {
        super.onPause()
        if (away) awayPaused = true
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(STATE_AWAY, away)
    }

    private fun done() {
        deskId?.let { desk -> org.desklink.mobile.helpers.ThreadHelper.execute { Asks.report(desk) } }
        if (!isFinishing) finish()
    }

    companion object {
        private const val STATE_AWAY = "away"
    }
}

/** Who asks for what, and Fix / Not now. With [confirm] false the page is already opening and only the title shows. */
@androidx.compose.runtime.Composable
fun FixContent(title: String, confirm: Boolean, onFix: () -> Unit, onNotNow: () -> Unit) {
    val t = tokens
    Box(Modifier.fillMaxSize().background(t.bg)) {
        org.desklink.mobile.ui.compose.Atmosphere()
        Column(Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically)) {
            Text(title, style = DeskLinkType.sheetTitle, color = t.text)
            if (confirm) {
                Text(stringResource(R.string.health_prompt_text), style = DeskLinkType.lead, color = t.textDim)
                PrimaryButton(stringResource(R.string.health_fix), onFix)
                org.desklink.mobile.ui.compose.DeskTextButton(stringResource(R.string.ask_not_now), onNotNow)
            }
        }
    }
}
