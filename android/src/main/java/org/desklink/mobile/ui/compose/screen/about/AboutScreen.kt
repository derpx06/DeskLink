/*
 * SPDX-FileCopyrightText: 2026 Tanish Ranjan <tanishranjan4@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.about

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.extensions.safeDrawingBottomPadding
import org.desklink.mobile.ui.about.AboutData
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.components.AppMark
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.components.glass
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import org.desklink.mobile.ui.compose.components.DeskLinkThemePreviews
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.tokens

/**
 * About: the app, what's new, help, links, then credits: derpx06 made DeskLink. The authors of code taken over from KDE
 * Connect are named in the source files' own notices.
 */
@Composable
fun AboutScreen(
    aboutData: AboutData,
    onOpenUrl: (String) -> Unit,
    onCopyDetails: () -> Unit,
    onLicensesClicked: () -> Unit,
    onEasterEggTriggered: () -> Unit = {},
    /** Plays the first-run tour again; null hides the row. */
    onReplayTour: (() -> Unit)? = null,
    whatsNewOpen: Boolean = false,
    /** The Updates controls (a section here and nowhere else); null hides them. */
    updates: (@Composable () -> Unit)? = null,
) {
    val bottomPadding = safeDrawingBottomPadding()
    val inPane = org.desklink.mobile.ui.compose.screen.settings.LocalSettingsPane.current
    // The page padding of the other screens: 12 on a phone, 24 inside the glass pane; 32 between blocks.
    val side = if (inPane) 24.dp else 12.dp
    val listState = androidx.compose.foundation.lazy.rememberLazyListState()
    org.desklink.mobile.ui.compose.TrackAtmosphere(listState)
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    LazyColumn(
        state = listState,
        modifier = Modifier.widthIn(max = 720.dp).fillMaxSize(),
        contentPadding = PaddingValues(start = side, end = side, top = 8.dp, bottom = bottomPadding.calculateBottomPadding() + 32.dp),
        verticalArrangement = Arrangement.spacedBy(32.dp),
    ) {
        item { AppCard(aboutData, onOpenUrl, onEasterEggTriggered) }
        item { WhatsNew(aboutData.versionName.substringBeforeLast('.'), whatsNewOpen) }
        updates?.let { content ->
            item {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    SectionLabel(stringResource(R.string.update_section))
                    androidx.compose.runtime.CompositionLocalProvider(org.desklink.mobile.ui.compose.components.LocalFlatRows provides false) { content() }
                }
            }
        }
        item {
            AboutGroup {
                aboutData.bugURL?.let { url ->
                    AboutRow(stringResource(R.string.about_report_problem), R.drawable.ic_baseline_bug_report_24, stringResource(R.string.about_report_problem_summary), IconHues.ring, { onOpenUrl(url) }) { OpenIcon() }
                }
                AboutRow(stringResource(R.string.about_copy_details), R.drawable.sym_content_paste, stringResource(R.string.about_copy_details_summary), IconHues.clipboard, onCopyDetails)
            }
        }
        item {
            AboutGroup {
                aboutData.sourceCodeURL?.let { url ->
                    AboutRow(stringResource(R.string.source_code), R.drawable.ic_baseline_code_24, stringResource(R.string.about_source_code_summary), IconHues.link, { onOpenUrl(url) }) { OpenIcon() }
                }
                aboutData.contributeURL?.let { url ->
                    AboutRow(stringResource(R.string.contribute), R.drawable.sym_star, stringResource(R.string.contribute_summary), IconHues.notes, { onOpenUrl(url) }) { OpenIcon() }
                }
                aboutData.privacyURL?.let { url ->
                    AboutRow(stringResource(R.string.privacy_policy), R.drawable.sym_encrypted, stringResource(R.string.privacy_policy_summary), IconHues.lock, { onOpenUrl(url) }) { OpenIcon() }
                }
                AboutRow(stringResource(R.string.licenses), R.drawable.ic_baseline_gavel_24, stringResource(R.string.about_licenses_summary), IconHues.bucket, onLicensesClicked, chevron = true)
                onReplayTour?.let { replay ->
                    AboutRow(stringResource(R.string.about_welcome_tour), R.drawable.sym_restart_alt, stringResource(R.string.about_welcome_tour_summary), IconHues.unlock, replay, chevron = true)
                }
            }
        }
    }
    }
}

/** Rows on one card, the same card as the settings: a line between them, from the words on. */
@Composable
private fun AboutGroup(content: @Composable () -> Unit) = org.desklink.mobile.ui.compose.screen.settings.SettingsGroup(content = content)

/** One row: the feature-coloured tile, the title, one dim line, and what trails it. */
@Composable
private fun AboutRow(
    title: String,
    @androidx.annotation.DrawableRes icon: Int,
    summary: String?,
    hue: Color,
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
    chevron: Boolean = false,
    trailing: @Composable RowScope.() -> Unit = {},
) = GroupRow(title, modifier, icon = icon, subtitle = summary, hue = hue, onClick = onClick, chevron = chevron, trailing = trailing)

/** The app: its glass mark, name, one line and the version, centred on the page. */
@Composable
private fun AppCard(aboutData: AboutData, onOpenUrl: (String) -> Unit, onEasterEggTriggered: () -> Unit) {
    val t = tokens
    Column(
        Modifier.fillMaxWidth().padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        // Three quick taps on the mark open the easter egg: a gesture, not a button, so TalkBack has nothing to announce.
        var taps by remember { mutableStateOf(listOf<Long>()) }
        AppMark(
            size = 80.dp,
            modifier = Modifier.pointerInput(Unit) {
                detectTapGestures {
                    val now = System.currentTimeMillis()
                    taps = (taps + now).filter { now - it <= 600 }
                    if (taps.size >= 3) { taps = emptyList(); onEasterEggTriggered() }
                }
            },
        )
        // The last word of the name in italic and the accent, as the other big names are.
        val cut = if (aboutData.name.endsWith("Link") && aboutData.name.length > 4) aboutData.name.length - 4 else -1
        Text(
            androidx.compose.ui.text.buildAnnotatedString {
                if (cut > 0) {
                    append(aboutData.name.substring(0, cut))
                    pushStyle(androidx.compose.ui.text.SpanStyle(fontStyle = androidx.compose.ui.text.font.FontStyle.Italic, color = t.accentText))
                    append(aboutData.name.substring(cut))
                    pop()
                } else append(aboutData.name)
            },
            style = DeskLinkType.displaySerif, color = t.text, modifier = Modifier.padding(top = 8.dp).semantics { heading(); contentDescription = aboutData.name },
        )
        Text(stringResource(R.string.about_tagline), style = DeskLinkType.rowSummary, color = t.textDim, textAlign = TextAlign.Center)
        // Inter and dim; only the build number is mono.
        val build = stringResource(R.string.about_build, aboutData.build)
        val line = stringResource(R.string.version, aboutData.versionName) + " \u00b7 " + build
        val at = line.lastIndexOf(aboutData.build)
        Text(
            androidx.compose.ui.text.buildAnnotatedString {
                append(line)
                if (at >= 0) addStyle(androidx.compose.ui.text.SpanStyle(fontFamily = MonoFamily), at, at + aboutData.build.length)
            },
            style = DeskLinkType.monoLabel, color = t.textDim, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 2.dp),
        )
        aboutData.developerURL?.let { url ->
            val pill = RoundedCornerShape(50)
            Row(
                Modifier.padding(top = 8.dp).heightIn(min = 48.dp).clip(pill).clickable(role = Role.Button) { onOpenUrl(url) },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(Modifier.glass(pill, strong = true).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.about_made_by, aboutData.developer), style = DeskLinkType.paneButton, color = t.accentText)
                    Icon(painterResource(R.drawable.sym_open_in_new), contentDescription = null, tint = t.accentText, modifier = Modifier.size(16.dp))
                }
            }
        }
    }
}

/** "What's new in <version>": one row of a glass group that opens a short list in plain words, animated unless motion is reduced. */
@Composable
private fun WhatsNew(version: String, startOpen: Boolean) {
    val t = tokens
    var open by rememberSaveable { mutableStateOf(startOpen) }
    val toggle = { open = !open }
    val reduced = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    AboutGroup { Column {
        AboutRow(
            stringResource(R.string.about_whats_new, version), R.drawable.sym_description,
            if (open) null else stringResource(R.string.about_whats_new_show), IconHues.notes, toggle,
            // TalkBack reads "expanded" or "collapsed" from these.
            modifier = Modifier.semantics { if (open) collapse { toggle(); true } else expand { toggle(); true } },
        ) {
            Icon(painterResource(if (open) R.drawable.sym_expand_less else R.drawable.sym_expand_more), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(16.dp))
        }
        androidx.compose.animation.AnimatedVisibility(
            visible = open,
            enter = if (reduced) androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(90)) else androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(220)) + androidx.compose.animation.expandVertically(androidx.compose.animation.core.tween(280)),
            exit = if (reduced) androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(90)) else androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(160)) + androidx.compose.animation.shrinkVertically(androidx.compose.animation.core.tween(160)),
        ) {
            Column(Modifier.fillMaxWidth().padding(start = 66.dp, end = 16.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                stringArrayResource(R.array.about_whats_new_items).forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text("\u2022", style = DeskLinkType.body, color = t.textDim)
                        Text(line, style = DeskLinkType.body, color = t.text)
                    }
                }
            }
        }
    } }
}

/** The row opens a web page outside the app. */
@Composable
private fun RowScope.OpenIcon() {
    Icon(painterResource(R.drawable.sym_open_in_new), contentDescription = null, tint = tokens.textFaint, modifier = Modifier.size(16.dp))
}

@DeskLinkThemePreviews
@Composable
private fun AboutScreenPreview() {
    val sample = AboutData(
        name = "DeskLink",
        icon = R.drawable.app_icon_mark_color,
        versionName = "0.3.0",
        build = "20300 · debug",
        developer = "derpx06",
        developerURL = "https://github.com/derpx06",
        bugURL = "https://github.com/derpx06/DeskLink/issues",
        sourceCodeURL = "https://github.com/derpx06/DeskLink",
    )
    DeskLinkTheme(context = LocalContext.current) {
        Surface { AboutScreen(sample, onOpenUrl = {}, onCopyDetails = {}, onLicensesClicked = {}) }
    }
}
