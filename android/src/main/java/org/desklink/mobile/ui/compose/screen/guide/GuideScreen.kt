/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.guide

import org.desklink.mobile.ui.compose.cardEdge
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.protocol.desklinkv9.Caps
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.ChecklistRow
import org.desklink.mobile.ui.compose.components.ChecklistState
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.TextScale
import org.desklink.mobile.ui.compose.components.FlatDivider
import org.desklink.mobile.ui.compose.screen.home.Blocker
import org.desklink.mobile.ui.compose.screen.home.HomeDerive
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteModel
import org.desklink.mobile.ui.compose.screen.settings.PermissionRow
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.screen.settings.actionLabel
import org.desklink.mobile.ui.compose.tokens
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import org.desklink.mobile.ui.compose.Atmosphere
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.components.AnimatedCheck
import org.desklink.mobile.ui.compose.components.frosted
import org.desklink.mobile.ui.compose.components.frostSource
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.components.rememberFrostSource
import org.desklink.mobile.ui.compose.screen.onboarding.LogoSettle
import org.desklink.mobile.ui.compose.screen.onboarding.reveal
import org.desklink.mobile.ui.compose.screen.guide.Guide.TROUBLE

/** What a guide card's button does. Every value has a destination in the activity (an exhaustive `when`). */
enum class GuideAction { PAIR, SEND_FILE, SEND_CLIPBOARD, DESK_SCREEN, SHARE_SCREEN, NOTIFICATIONS, TERMINALS, NOTES, RING, LOCK, GLIDE, TILES, RETRY, WIFI }

/**
 * One task: [how] says how in one line (formatted with the computer's name), [button] runs [action]. [needsComputer]: it says
 * "Pair a computer first" until one is paired. [blockedBy] is the Home action whose state it shares, so a card says why it
 * cannot run now exactly as Home does. [atComputer]: done at the computer, nothing to press here.
 */
class GuideCard(
    val id: String,
    @DrawableRes val icon: Int,
    @StringRes val title: Int,
    @StringRes val how: Int,
    @StringRes val button: Int? = null,
    val action: GuideAction? = null,
    val needsComputer: Boolean = true,
    val blockedBy: String? = null,
    val atComputer: Boolean = false,
)

/** Why a card cannot run now: nothing, no computer, or the Home blocker (with its fix). */
sealed interface GuideStatus {
    data object Ready : GuideStatus
    data object NeedsPair : GuideStatus
    data class Blocked(val blocker: Blocker) : GuideStatus
}

/** The guide's cards and their state: pure, so a test can check every card without drawing it. */
object Guide {
    const val TROUBLE = "trouble"

    val cards = listOf(
        GuideCard("pair", R.drawable.sym_qr_code_scanner, R.string.guide_pair_title, R.string.guide_pair_how, R.string.guide_pair_button, GuideAction.PAIR, needsComputer = false),
        GuideCard("send", R.drawable.sym_upload_file, R.string.guide_send_title, R.string.guide_send_how, R.string.guide_send_button, GuideAction.SEND_FILE, blockedBy = PaletteModel.Action.SEND_FILES),
        GuideCard("clipboard", R.drawable.sym_content_paste, R.string.guide_clip_title, R.string.guide_clip_how, R.string.guide_clip_button, GuideAction.SEND_CLIPBOARD, blockedBy = PaletteModel.Action.SEND_CLIPBOARD),
        GuideCard("desk_screen", R.drawable.sym_desktop_windows, R.string.guide_desk_title, R.string.guide_desk_how, R.string.guide_desk_button, GuideAction.DESK_SCREEN, blockedBy = PaletteModel.Action.DESK_SCREEN),
        GuideCard("extend", R.drawable.sym_aspect_ratio, R.string.guide_extend_title, R.string.guide_extend_how, R.string.guide_desk_button, GuideAction.DESK_SCREEN, blockedBy = PaletteModel.Action.DESK_SCREEN),
        GuideCard("share_screen", R.drawable.sym_mobile_screen_share, R.string.guide_share_title, R.string.guide_share_how, R.string.guide_share_button, GuideAction.SHARE_SCREEN, blockedBy = PaletteModel.Action.SHARE_SCREEN),
        GuideCard("notifications", R.drawable.sym_notifications, R.string.guide_notif_title, R.string.guide_notif_how, R.string.guide_notif_button, GuideAction.NOTIFICATIONS),
        GuideCard("terminals", R.drawable.sym_terminal, R.string.guide_term_title, R.string.guide_term_how, R.string.guide_term_button, GuideAction.TERMINALS),
        GuideCard("notes", R.drawable.sym_edit_note, R.string.guide_notes_title, R.string.guide_notes_how, R.string.guide_notes_button, GuideAction.NOTES),
        GuideCard("find", R.drawable.sym_vibration, R.string.guide_find_title, R.string.guide_find_how, R.string.guide_find_button, GuideAction.RING, blockedBy = PaletteModel.Action.RING),
        GuideCard("lock", R.drawable.sym_lock, R.string.guide_lock_title, R.string.guide_lock_how, R.string.guide_lock_button, GuideAction.LOCK, blockedBy = PaletteModel.Action.LOCK),
        GuideCard("glide", R.drawable.sym_mouse, R.string.guide_glide_title, R.string.guide_glide_how, R.string.guide_glide_button, GuideAction.GLIDE),
        GuideCard("tiles", R.drawable.sym_tune, R.string.guide_tiles_title, R.string.guide_tiles_how, R.string.guide_tiles_button, GuideAction.TILES, needsComputer = false),
        GuideCard("top_bar", R.drawable.sym_more_vert, R.string.guide_topbar_title, R.string.guide_topbar_how, needsComputer = false, atComputer = true),
        GuideCard(TROUBLE, R.drawable.sym_link_off, R.string.guide_trouble_title, R.string.guide_trouble_how, R.string.guide_trouble_retry, GuideAction.RETRY, needsComputer = false),
    )

    fun status(card: GuideCard, state: HomeState?): GuideStatus = when {
        card.needsComputer && state == null -> GuideStatus.NeedsPair
        card.id == "extend" && state != null && Caps.EXTEND_NONE in state.offers.lacks -> GuideStatus.Blocked(Blocker.CANT_EXTEND)
        state != null && card.blockedBy != null -> HomeDerive.blocker(state, card.blockedBy)?.let(GuideStatus::Blocked) ?: GuideStatus.Ready
        else -> GuideStatus.Ready
    }
}

/**
 * "Get started": every task as a numbered step on a glass card with one button that does it, under the app mark, with the primary
 * action pinned on a frosted bar. A step that cannot run now says why and what fixes it ([onAction] gets [GuideAction.PAIR] for
 * "Pair a computer first"; [onBlocked] explains a Home blocker and offers its fix). [state] is null before a computer is paired.
 * [trouble] are the background-running rows (battery, the maker's own switch). [tiles]: this Android can add a tile from here (13+).
 *
 * [onBack] null: the guide is the detail pane of Settings (a wide window): glass beside the list, no back arrow, no page ground of
 * its own. Otherwise it is a page: the page ground and glow, a back arrow.
 */
@Composable
internal fun GuideScreen(
    state: HomeState?,
    onBack: (() -> Unit)?,
    onAction: (GuideAction) -> Unit,
    onBlocked: (card: GuideCard, title: String, blocker: Blocker) -> Unit = { _, _, _ -> },
    trouble: List<PermissionRow> = emptyList(),
    tiles: Boolean = true,
    scroll: ScrollState = rememberScrollState(),
) {
    val t = tokens
    val name = state?.name ?: stringResource(R.string.guide_your_computer)
    val inPane = onBack == null
    val source = rememberFrostSource()
    val sendCard = Guide.cards.first { it.id == "send" }
    val sendTitle = stringResource(sendCard.title)
    val sendBlocked = state?.let { Guide.status(sendCard, it) } as? GuideStatus.Blocked
    Box(Modifier.fillMaxSize().then(if (inPane) Modifier else Modifier.background(t.bg))) {
        if (!inPane) Atmosphere(scroll = { scroll.value.toFloat() })
        Column(Modifier.align(Alignment.TopCenter).widthIn(max = 640.dp).fillMaxSize().then(if (inPane) Modifier.padding(top = 12.dp) else Modifier.screenTopPadding())) {
            if (onBack != null) ScreenHeader(onBack)
            Box(Modifier.weight(1f).fillMaxWidth()) {
                Column(Modifier.fillMaxSize().frostSource(source).verticalScroll(scroll).padding(horizontal = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    // A page is titled like every other one; in the pane the mark heads it.
                    if (!inPane) Column(Modifier.padding(bottom = 6.dp).reveal(0)) {
                        org.desklink.mobile.ui.compose.screen.settings.PageTitle(stringResource(R.string.guide_title))
                        Text(stringResource(R.string.guide_subtitle), style = DeskLinkType.meta, color = t.textDim, modifier = Modifier.padding(top = 6.dp))
                    } else Column(Modifier.fillMaxWidth().reveal(0), horizontalAlignment = Alignment.CenterHorizontally) {
                        LogoSettle(56.dp)
                        Text(stringResource(R.string.guide_title), style = DeskLinkType.screenTitle, color = t.text, modifier = Modifier.padding(top = 4.dp).semantics { heading() })
                        Text(stringResource(R.string.guide_subtitle), style = DeskLinkType.rowSummary, color = t.textDim, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 8.dp, start = 8.dp, end = 8.dp))
                    }
                    Guide.cards.forEachIndexed { i, card ->
                        CardView(card, i + 1, state, name, onAction, onBlocked, trouble, tiles, Modifier.reveal(minOf(i + 1, 4)))
                    }
                    // Room for the bar: the last step scrolls clear above it.
                    Spacer(Modifier.height(100.dp))
                    Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
                }
                // The pinned primary action on the frosted bar: Pair a computer, or the first thing to do once paired.
                Box(
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth().navigationBarsPadding().padding(start = 12.dp, end = 12.dp, bottom = 12.dp)
                        .frosted(source, RoundedCornerShape(26.dp)).padding(12.dp),
                ) {
                    if (state == null) PrimaryButton(stringResource(R.string.guide_pair_button), { onAction(GuideAction.PAIR) }, Modifier.fillMaxWidth(), height = 56.dp)
                    else if (sendBlocked != null) PrimaryButton(stringResource(R.string.guide_send_button), { onBlocked(sendCard, sendTitle, sendBlocked.blocker) }, Modifier.fillMaxWidth(), height = 56.dp)
                    else PrimaryButton(stringResource(R.string.guide_send_button), { onAction(GuideAction.SEND_FILE) }, Modifier.fillMaxWidth(), height = 56.dp)
                }
            }
        }
    }
}

/** One step on a glass card: its number (a check drawing itself once done), the title, the one-line how, then what the person can press (or why it cannot run now and the fix). */
@Composable
private fun CardView(
    card: GuideCard,
    number: Int,
    state: HomeState?,
    name: String,
    onAction: (GuideAction) -> Unit,
    onBlocked: (card: GuideCard, title: String, blocker: Blocker) -> Unit,
    trouble: List<PermissionRow>,
    tiles: Boolean,
    modifier: Modifier = Modifier,
) {
    val t = tokens
    val peer = org.desklink.mobile.ui.compose.screen.home.HomeDerive.peerArgs(androidx.compose.ui.platform.LocalContext.current.resources, state?.let { org.desklink.mobile.ui.compose.screen.home.HomeDerive.kindOf(it) }, name)
    val title = stringResource(card.title, *peer)
    val status = Guide.status(card, state)
    val done = (card.action == GuideAction.PAIR && state != null) || (card.id == TROUBLE && trouble.isNotEmpty() && trouble.all { it.granted })
    val doneLabel = stringResource(R.string.perm_on)
    val shape = DeskLinkShape.group
    // At the largest fonts the number goes, so the words keep the width.
    val badge = androidx.compose.ui.platform.LocalDensity.current.fontScale <= TextScale.LARGE
    Column(modifier.fillMaxWidth().background(t.surface, shape).cardEdge(shape).clip(shape).semantics(mergeDescendants = false) { if (done) stateDescription = doneLabel }) {
        Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            if (badge) StepBadge(card.icon, card.hue(), done, status is GuideStatus.Blocked || status is GuideStatus.NeedsPair)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(title, style = DeskLinkType.rowTitle, color = t.text, modifier = Modifier.semantics { heading() })
                val how = if (card.action == GuideAction.PAIR && state != null) stringResource(R.string.guide_pair_how_paired, name) else stringResource(card.how, *peer)
                Text(how, style = DeskLinkType.rowSummary, color = t.textDim)
                if (card.atComputer) Note(R.drawable.sym_desktop_windows, stringResource(R.string.guide_on_computer))
                when (status) {
                    GuideStatus.NeedsPair -> {
                        Note(R.drawable.sym_warning, stringResource(R.string.guide_needs_pair), warn = true)
                        SecondaryButton(stringResource(R.string.guide_pair_button), { onAction(GuideAction.PAIR) }, height = 48.dp, tonal = true)
                    }
                    is GuideStatus.Blocked -> {
                        Note(R.drawable.sym_warning, stringResource(HomeDerive.message(status.blocker), title, name), warn = true)
                        val fix = HomeDerive.fixLabel(HomeDerive.fix(status.blocker))
                        SecondaryButton(stringResource(fix ?: card.button ?: R.string.guide_open, *peer), { onBlocked(card, title, status.blocker) }, height = 48.dp, tonal = true)
                    }
                    GuideStatus.Ready -> {
                        val label = if (card.action == GuideAction.PAIR && state != null) R.string.guide_pair_another else card.button
                        val action = card.action?.takeIf { it != GuideAction.TILES || tiles }
                        if (label != null && action != null) SecondaryButton(stringResource(label, *peer), { onAction(action) }, height = 48.dp, tonal = true)
                    }
                }
                if (card.id == TROUBLE) SecondaryButton(stringResource(R.string.guide_trouble_wifi), { onAction(GuideAction.WIFI) }, height = 48.dp)
            }
        }
        // The card's full width: each row has a title, a line and its own control. Never hidden once allowed: it says "On".
        if (card.id == TROUBLE) trouble.forEachIndexed { i, row ->
            ChecklistRow(
                icon = row.icon,
                title = row.title,
                description = row.summary,
                state = if (row.granted) ChecklistState.Done else ChecklistState.Todo,
                actionLabel = stringResource(row.actionLabel()),
                doneLabel = stringResource(R.string.perm_on),
                onClick = if (row.granted) null else row.allow,
                last = i == trouble.lastIndex,
            )
        }
    }
}

/** The feature's colour, as in "All actions"; a step only the guide has is grey there. */
private fun GuideCard.hue() = org.desklink.mobile.ui.compose.screen.home.AllActions.hue(
    when (id) { "send" -> "send-files"; "desk_screen" -> "desk-screen"; "share_screen" -> "share-screen"; "notifications" -> "note"; "find" -> "ring"; "glide" -> "send-link"; else -> id },
)

/** The step's glyph on a 44 dp rounded tile (the radius of the other tiles); once [done] it is the check, drawn on. [warn]: the step cannot run yet (amber ring). */
@Composable
private fun StepBadge(@DrawableRes icon: Int, hue: androidx.compose.ui.graphics.Color, done: Boolean, warn: Boolean) {
    val t = tokens
    Box(
        Modifier.size(44.dp).background(if (done) t.mint.copy(alpha = 0.18f) else t.hueTint(hue).tile, DeskLinkShape.card).then(if (warn) Modifier.border(1.dp, t.amber, DeskLinkShape.card) else Modifier).clearAndSetSemantics { },
        contentAlignment = Alignment.Center,
    ) {
        if (!done) Icon(painterResource(icon), contentDescription = null, tint = t.hueTint(hue).glyph, modifier = Modifier.size(24.dp))
        AnimatedCheck(done, size = 28.dp)
    }
}

/** A short line with an icon under the "how": where it is done, or why it cannot be done now. */
@Composable
private fun Note(@DrawableRes icon: Int, text: String, warn: Boolean = false) {
    val t = tokens
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Icon(painterResource(icon), contentDescription = null, tint = if (warn) t.amber else t.textDim, modifier = Modifier.size(18.dp))
        Text(text, fontSize = 13.sp, lineHeight = 18.sp, color = t.text, modifier = Modifier.weight(1f))
    }
}
