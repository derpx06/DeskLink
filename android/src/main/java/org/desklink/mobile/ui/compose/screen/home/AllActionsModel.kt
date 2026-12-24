/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.ui.graphics.Color
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.screen.home.PaletteModel.Action

/** The six groups of the "All actions" screen, in the order they are listed. */
enum class ActionGroup(@StringRes val title: Int) {
    SHARE(R.string.all_group_share),
    SCREEN(R.string.all_group_screen),
    NOTES(R.string.all_group_notes),
    COMPUTER(R.string.all_group_computer),
    PHONE(R.string.all_group_phone),
    HELP(R.string.all_group_help),
}

/** A palette action that no feature row opens ("New terminal", "New note"): listed beside the feature it belongs to. */
class ExtraAction(val action: String, @DrawableRes val icon: Int, @StringRes val title: Int, @StringRes val line: Int)

/** One row: a feature of [Everything], or an [ExtraAction]. Exactly one of them is set. */
class ActionEntry(val group: ActionGroup, val feature: Feature? = null, val extra: ExtraAction? = null) {
    val id: String get() = feature?.id ?: extra!!.action
}

/**
 * What "All actions" lists: every feature of [Everything] and every action of [PaletteModel.offeredActions], each once, in six
 * groups. Pure, so a test can say that nothing is missing or listed twice.
 */
object AllActions {
    private val groups = mapOf(
        "send-files" to ActionGroup.SHARE, "send-link" to ActionGroup.SHARE, "clipboard" to ActionGroup.SHARE, "bucket" to ActionGroup.SHARE,
        "desk-screen" to ActionGroup.SCREEN, "extend" to ActionGroup.SCREEN, "share-screen" to ActionGroup.SCREEN,
        Everything.GLIDE to ActionGroup.SCREEN, "sound" to ActionGroup.SCREEN,
        "terminals" to ActionGroup.NOTES, "notes" to ActionGroup.NOTES,
        "lock" to ActionGroup.COMPUTER, "unlock" to ActionGroup.COMPUTER, "ring" to ActionGroup.COMPUTER, "ping" to ActionGroup.COMPUTER,
        Everything.MEDIA to ActionGroup.COMPUTER, "pair" to ActionGroup.COMPUTER,
        Everything.NOTIFICATIONS to ActionGroup.PHONE, Everything.DESK_NOTIFICATIONS to ActionGroup.PHONE,
        Everything.CALLS to ActionGroup.PHONE, Everything.CONTACTS to ActionGroup.PHONE, "tiles" to ActionGroup.PHONE,
        "guide" to ActionGroup.HELP,
    )

    /** One hue per row, the same as Home's shortcuts where Home has one. */
    private val hues = mapOf(
        "send-files" to IconHues.send, "send-link" to IconHues.link, "clipboard" to IconHues.clipboard, "bucket" to IconHues.bucket,
        "desk-screen" to IconHues.computer, "extend" to IconHues.computer, "share-screen" to IconHues.unlock, Everything.GLIDE to IconHues.link,
        "sound" to IconHues.sound, "terminals" to IconHues.terminals, "notes" to IconHues.notes, "lock" to IconHues.lock, "unlock" to IconHues.unlock,
        "ring" to IconHues.ring, "ping" to IconHues.computer, Everything.MEDIA to IconHues.bucket, "pair" to IconHues.link,
        Everything.NOTIFICATIONS to IconHues.notes, Everything.DESK_NOTIFICATIONS to IconHues.notes, Everything.CALLS to IconHues.lock,
        Everything.CONTACTS to IconHues.clipboard, "tiles" to IconHues.more, "guide" to IconHues.more,
        "new-terminal" to IconHues.terminals, "new-note" to IconHues.notes,
        // The search's names for the same things.
        "send-clipboard" to IconHues.clipboard, "extend-screen" to IconHues.computer, "pair-another" to IconHues.link,
        "note" to IconHues.notes, "snippet" to IconHues.notes, "file" to IconHues.send, "computer" to IconHues.computer,
    )

    /** [id] is a feature's ("sound"), an action's ("action:ring") or a found thing's ("note:12"). */
    fun hue(id: String): Color = hues[id] ?: hues[id.substringBefore(':')] ?: hues[id.substringAfter(':')]
        ?: SettingsPage.entries.firstOrNull { id.startsWith("settings:" + it.route) }?.hue ?: IconHues.more

    /** Beside the feature whose group they share, right after it. */
    private val extras = mapOf(
        "terminals" to ExtraAction(Action.NEW_TERMINAL, R.drawable.sym_terminal, R.string.tab_quick_new_terminal, R.string.all_new_terminal_line),
        "notes" to ExtraAction(Action.NEW_NOTE, R.drawable.sym_edit_note, R.string.tab_quick_new_note, R.string.all_new_note_line),
    )

    /** Actions that only send something or ask for something here: the screen stays up under their message instead of closing. */
    val STAYS = setOf(
        Action.SEND_FILES, Action.SEND_CLIPBOARD, Action.SEND_LINK, Action.DESK_SCREEN, Action.EXTEND_SCREEN, Action.RING, Action.PING, Action.LOCK, Action.UNLOCK, Action.SHARE_SCREEN,
    )

    val entries: List<ActionEntry> = Everything.features.flatMap { f ->
        val group = groups.getValue(f.id)
        listOfNotNull(ActionEntry(group, feature = f), extras[f.id]?.let { ActionEntry(group, extra = it) })
    }

    /** The entries by group, in [ActionGroup] order. */
    val grouped: List<Pair<ActionGroup, List<ActionEntry>>> = ActionGroup.entries.map { g -> g to entries.filter { it.group == g } }
}
