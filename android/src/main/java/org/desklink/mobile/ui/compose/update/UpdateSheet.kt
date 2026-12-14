/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.update

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.collectionInfo
import androidx.compose.ui.semantics.CollectionInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import androidx.compose.ui.text.withStyle
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.DeskTextButton
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.update.InstallSource

/**
 * The sheet's content (docs/UPDATES.md 6.3, owner-approved mock v4, restyled flat): a calm picture (hidden on a screen under
 * 480 dp tall), title and what you have, the first three notes as flat rows, the install source and ONE primary action for it, Not
 * now and Skip this version as text buttons, then the checksum disclosure on GitHub installs. A required update swaps the notes for
 * its sentence and offers the primary action only. DELIBERATE: a required sheet can still be left with Back, a swipe or a tap
 * outside (DeskLink keeps working offline: notes, terminals, Bucket), but that never counts as Skip or Later: the coordinator ignores
 * both for a Required state, so the sheet comes back on the next open (UpdateOpenCoordinatorTest, aRequiredSheetBackDoesNotSkipAndReturns). The caller scrolls it (large text) inside the sheet.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun UpdateSheetContent(model: UpdateSheetModel, actions: UpdateSheetActions, modifier: Modifier = Modifier, verifyOpen: Boolean = false) {
    val t = tokens
    val title = stringResource(if (model.required) R.string.update_required_title else R.string.update_title, model.version)
    val focus = remember { FocusRequester() }
    Column(
        modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 24.dp).semantics { paneTitle = title },
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // A landscape phone has no height to spare: the picture goes, the words and buttons keep the room.
        if (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp >= 480) UpdateIllustrationCard(model.version, warning = model.required)
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                title, style = org.desklink.mobile.ui.compose.DeskLinkType.sheetTitle, color = t.text,
                modifier = Modifier.semantics { heading() },
            )
            Versions(model)
        }
        if (model.required) {
            Text(
                model.requiredReason ?: stringResource(R.string.update_required_body, model.requiredMajorMinor),
                style = org.desklink.mobile.ui.compose.DeskLinkType.lead, color = t.text,
            )
        } else if (model.notes.isNotEmpty()) {
            val shown = model.notes.take(3)
            Column(Modifier.semantics { collectionInfo = CollectionInfo(rowCount = shown.size, columnCount = 1) }) { shown.forEach { UpdateNoteRow(it) } }
        }
        SourceLine(model)
        PrimaryButton(
            primaryLabel(model.source), actions.onPrimary, icon = R.drawable.sym_arrow_downward,
            modifier = Modifier.fillMaxWidth().focusRequester(focus),
        )
        androidx.compose.runtime.LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
        if (!model.required) {
            // Side by side; under 320 dp, or when a label would wrap mid-word at a large font, one under the other.
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(0.dp), modifier = Modifier.fillMaxWidth()) {
                DeskTextButton(stringResource(R.string.update_not_now), actions.onNotNow, modifier = Modifier.weight(1f))
                DeskTextButton(stringResource(R.string.update_skip), actions.onSkip, modifier = Modifier.weight(1f))
            }
        }
        // Last, so the primary action and Not now / Skip stay in view: the checksum and the signature sentence open on demand.
        if (model.source == InstallSource.GITHUB) VerifyDownload(model.sha256, actions.onCopyChecksum, verifyOpen)
    }
}

/** "You have 0.3.0", and on the beta channel "0.4.0 · beta" after it; one line of words, not pills. TalkBack hears both versions in one go. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Versions(model: UpdateSheetModel) {
    val t = tokens
    val spoken = stringResource(if (model.beta) R.string.update_versions_spoken_beta else R.string.update_versions_spoken, model.installed, model.version)
    FlowRow(
        Modifier.semantics(mergeDescendants = true) { contentDescription = spoken },
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(2.dp), itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(R.string.update_have, model.installed), style = DeskLinkType.rowSummary, color = t.textDim)
        // The arrow belongs to the new version: when the row wraps they go together, never an arrow left at a line's end.
        if (model.beta) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Icon(painterResource(R.drawable.sym_arrow_forward), contentDescription = null, tint = t.textDim, modifier = Modifier.size(16.dp)) // sym_arrow_forward is autoMirrored: it already points the right way in RTL
            Text(stringResource(R.string.update_new_beta, model.version), style = DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = t.accentText)
        }
    }
}

/** Where the update comes from, in one line: "GitHub download · APK · 24 MB · opens in your browser". */
@Composable
private fun SourceLine(model: UpdateSheetModel) {
    val t = tokens
    val (chip, line) = when (model.source) {
        InstallSource.GOOGLE_PLAY -> R.string.update_source_play to stringResource(R.string.update_source_play_line)
        InstallSource.FDROID -> R.string.update_source_fdroid to stringResource(R.string.update_source_fdroid_line)
        InstallSource.GITHUB -> R.string.update_source_github to
            (model.sizeText?.let { stringResource(R.string.update_source_github_line, it) } ?: stringResource(R.string.update_source_github_line_nosize))
        InstallSource.OTHER_STORE -> R.string.update_source_release to stringResource(R.string.update_source_release_line)
    }
    Text(
        androidx.compose.ui.text.buildAnnotatedString {
            withStyle(androidx.compose.ui.text.SpanStyle(fontWeight = FontWeight.Medium, color = t.text)) { append(stringResource(chip)) }
            append(" · ")
            append(line)
        },
        style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim,
    )
}

@Composable
internal fun primaryLabel(source: InstallSource): String = stringResource(
    when (source) {
        InstallSource.GOOGLE_PLAY -> R.string.update_btn_play
        InstallSource.GITHUB -> R.string.update_btn_download
        InstallSource.FDROID -> R.string.update_btn_fdroid
        InstallSource.OTHER_STORE -> R.string.update_btn_release
    },
)

/** "Verify the download": a flat disclosure row holding the full SHA-256 and a Copy button, under a hairline. */
@Composable
private fun VerifyDownload(sha: String?, onCopy: (String) -> Unit, startOpen: Boolean) {
    val t = tokens
    var open by rememberSaveable { mutableStateOf(startOpen) }
    val toggle = { open = !open }
    Column(Modifier.fillMaxWidth()) {
        FlatDivider(start = 0.dp)
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp)
                .semantics { if (open) collapse { toggle(); true } else expand { toggle(); true } }
                .clickable(onClick = toggle),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(stringResource(R.string.update_verify), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium), color = t.accentText, modifier = Modifier.weight(1f))
            Icon(painterResource(if (open) R.drawable.sym_expand_less else R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
        }
        if (open) {
            // The hash is shown eight characters at a time: it wraps between groups, never inside one. Copy gives it whole.
            if (sha != null) Row(Modifier.fillMaxWidth().padding(bottom = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.update_checksum, sha.chunked(8).joinToString(" ")), fontFamily = MonoFamily, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = t.text, textAlign = TextAlign.Start, modifier = Modifier.weight(1f))
                DeskTextButton(stringResource(R.string.update_copy), { onCopy(sha) })
            }
            Text(stringResource(R.string.update_signature_note), style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = t.textDim, modifier = Modifier.padding(bottom = 8.dp))
        }
    }
}
