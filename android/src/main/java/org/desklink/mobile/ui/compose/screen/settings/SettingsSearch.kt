/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.settings

import android.content.Context
import androidx.annotation.StringRes
import org.desklink.mobile.R
import org.desklink.mobile.protocol.desklinkv9.Caps

/** A setting as the search sees it: the page it lives on, its title, and the line under it. */
data class SettingsEntry(val page: SettingsPage, val title: String, val summary: String? = null, val keywords: String = "", val anchor: String? = null,
    /** The section itself (not one of its rows). */
    val isPage: Boolean = false,
) {
    /** Where a result opens: the section, at the part of it the row is in. */
    val route: String get() = anchor?.let(page::at) ?: page.route
}

/**
 * What the Settings search looks through: every row of every page (title and summary), plus the pages themselves.
 * SettingsSearchTest checks this list against the rows SettingsTab.kt really builds, so a row added to a page but not
 * here fails there instead of being unfindable.
 */
object SettingsIndex {
    /** [needsDesk]: the row exists only while a computer is paired (it is not on the page without one). */
    class Row(
        val page: SettingsPage, @StringRes val title: Int, @StringRes val summary: Int? = null, val needsDesk: Boolean = false,
        /** The row is there only with a computer (another phone or tablet takes no sound from this one). */
        val needsComputer: Boolean = false,
        /** Words people may look for that the title does not say ("glide", "mouse", "edge"): searched, never shown. */
        @StringRes val keywords: Int? = null,
        /** The part of a long page the row is in ("files" on Sharing): where a result or a link lands. */
        val anchor: String? = null,
        /** What a computer that cannot do it says ([Caps]), and the line that is true then. */
        val unless: Pair<String, Int>? = null,
    ) {
        val route: String get() = anchor?.let(page::at) ?: page.route
    }

    val rows: List<Row> = listOf(
        // This device: the old Connection and Appearance pages and the always-on notification.
        Row(SettingsPage.DEVICE, R.string.settings_phone_name, R.string.sum_settings_phone_name, keywords = R.string.kw_settings_phone_name),
        Row(SettingsPage.DEVICE, R.string.settings_connect_on_startup, R.string.settings_connect_on_startup_summary, keywords = R.string.kw_settings_connect_on_startup),
        Row(SettingsPage.DEVICE, R.string.settings_keep_awake, R.string.settings_keep_awake_summary, needsDesk = true, keywords = R.string.kw_settings_keep_awake),
        Row(SettingsPage.DEVICE, R.string.home_pair_another, R.string.sum_home_pair_another, keywords = R.string.kw_home_pair_another),
        Row(SettingsPage.DEVICE, R.string.show_code_title, R.string.sum_show_code, keywords = R.string.kw_show_code),
        Row(SettingsPage.DEVICE, R.string.your_devices_title, R.string.sum_your_devices, keywords = R.string.kw_your_devices),
        Row(SettingsPage.DEVICE, R.string.settings_theme, R.string.sum_settings_theme, keywords = R.string.kw_settings_theme),
        Row(SettingsPage.DEVICE, R.string.setting_dynamic_colors, R.string.settings_dynamic_colors_summary, keywords = R.string.kw_setting_dynamic_colors),
        Row(SettingsPage.DEVICE, R.string.setting_persistent_notification_oreo, R.string.setting_persistent_notification_description, keywords = R.string.kw_setting_persistent_notification_oreo),
        // Sharing: the old Notifications, Clipboard, Calls, Sound and Files pages, each a part of the page.
        Row(SettingsPage.SHARING, R.string.settings_phone_notifications, R.string.settings_desk_notifications_summary, keywords = R.string.kw_settings_phone_notifications, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.sg_choose_apps, R.string.sg_choose_apps_summary, keywords = R.string.kw_sg_choose_apps, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_desk_shows_notifications, R.string.settings_desk_shows_notifications_summary, keywords = R.string.kw_settings_desk_shows_notifications, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_private_notifications, R.string.settings_private_notifications_summary, keywords = R.string.kw_settings_private_notifications, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_desk_notifications_here, R.string.settings_desk_notifications_here_summary, keywords = R.string.kw_settings_desk_notifications_here, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_command_alerts, R.string.settings_command_alerts_summary, keywords = R.string.kw_settings_command_alerts, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_activity_on, R.string.settings_activity_on_summary, keywords = R.string.kw_settings_activity_on, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_dnd_share, R.string.sum_settings_dnd_share, keywords = R.string.kw_settings_dnd_share, anchor = "notifications", unless = Caps.DND_NONE to R.string.cant_dnd),
        Row(SettingsPage.SHARING, R.string.select_ringtone, R.string.sum_select_ringtone, keywords = R.string.kw_select_ringtone, anchor = "notifications"),
        Row(SettingsPage.SHARING, R.string.settings_phone_clipboard, R.string.sum_settings_phone_clipboard, keywords = R.string.kw_settings_phone_clipboard, anchor = "clipboard"),
        Row(SettingsPage.SHARING, R.string.settings_desk_clipboard, R.string.settings_desk_clipboard_summary, keywords = R.string.kw_settings_desk_clipboard, anchor = "clipboard"),
        Row(SettingsPage.SHARING, R.string.home_send_clipboard, R.string.sum_home_send_clipboard, keywords = R.string.kw_home_send_clipboard, anchor = "clipboard"),
        Row(SettingsPage.SHARING, R.string.settings_calls_on, R.string.settings_calls_on_summary, keywords = R.string.kw_settings_calls_on, anchor = "calls"),
        Row(SettingsPage.SHARING, R.string.settings_show_caller, R.string.settings_show_caller_summary, keywords = R.string.kw_settings_show_caller, anchor = "calls"),
        Row(SettingsPage.SHARING, R.string.settings_desk_sound, R.string.settings_desk_sound_summary, keywords = R.string.kw_settings_desk_sound, anchor = "sound"),
        Row(SettingsPage.SHARING, R.string.sound_phone_there, R.string.sound_phone_there_summary, needsComputer = true, keywords = R.string.kw_settings_desk_sound, anchor = "sound"),
        Row(SettingsPage.SHARING, R.string.sound_phone_mic, R.string.sound_phone_mic_summary, needsComputer = true, keywords = R.string.kw_settings_mic_consent, anchor = "sound"),
        Row(SettingsPage.SHARING, R.string.settings_desk_may_play, R.string.settings_desk_may_play_summary, keywords = R.string.kw_settings_desk_may_play, anchor = "sound"),
        Row(SettingsPage.SHARING, R.string.settings_mic_consent, R.string.settings_mic_consent_summary, keywords = R.string.kw_settings_mic_consent, anchor = "sound"),
        Row(SettingsPage.SHARING, R.string.settings_phone_media, R.string.settings_phone_media_summary, keywords = R.string.kw_settings_phone_media, anchor = "sound"),
        Row(SettingsPage.SHARING, R.string.settings_bucket_with, R.string.more_bucket_summary, keywords = R.string.kw_settings_bucket_with, anchor = "files"),
        Row(SettingsPage.SHARING, R.string.settings_downloads_folder, R.string.sum_settings_downloads_folder, keywords = R.string.kw_settings_downloads_folder, anchor = "files"),
        Row(SettingsPage.SHARING, R.string.sg_files_default_folder, R.string.sum_sg_files_default_folder, keywords = R.string.kw_sg_files_default_folder, anchor = "files"),
        Row(SettingsPage.SHARING, R.string.settings_gallery_send, R.string.sum_settings_gallery_send, keywords = R.string.kw_settings_gallery_send, anchor = "files"),
        Row(SettingsPage.SHARING, R.string.settings_gallery_screenshots, R.string.sum_settings_gallery_screenshots, keywords = R.string.kw_settings_gallery_screenshots, anchor = "files"),
        Row(SettingsPage.SHARING, R.string.settings_gallery_camera, R.string.sum_settings_gallery_camera, keywords = R.string.kw_settings_gallery_camera, anchor = "files"),
        Row(SettingsPage.SHARING, R.string.settings_contacts_share, R.string.sum_settings_contacts_share, keywords = R.string.kw_settings_contacts_share, anchor = "files"),
        // Screen and control: the old Control page.
        Row(SettingsPage.CONTROL, R.string.settings_glide, R.string.sum_settings_glide, keywords = R.string.kw_settings_glide),
        Row(SettingsPage.CONTROL, R.string.mousepad_sensitivity_settings_title, R.string.sum_mousepad_sensitivity, keywords = R.string.kw_mousepad_sensitivity_settings_title),
        Row(SettingsPage.CONTROL, R.string.mousepad_scroll_direction_title, R.string.settings_scroll_reverse_summary, keywords = R.string.kw_mousepad_scroll_direction_title),
        Row(SettingsPage.PRIVACY, R.string.settings_session_password, R.string.sum_settings_session_password, keywords = R.string.kw_settings_session_password),
        Row(SettingsPage.PRIVACY, R.string.settings_session_gate, R.string.sum_settings_session_gate, keywords = R.string.kw_settings_session_gate),
        Row(SettingsPage.PRIVACY, R.string.settings_unlock_nearby, R.string.sum_settings_unlock_nearby, keywords = R.string.kw_settings_unlock_nearby, unless = Caps.UNLOCK_NONE to R.string.cant_unlock),
        Row(SettingsPage.PRIVACY, R.string.device_encryption, R.string.settings_paired_key, keywords = R.string.kw_device_encryption),
        Row(SettingsPage.PRIVACY, R.string.privacy_policy, R.string.privacy_policy_summary, keywords = R.string.kw_privacy_policy),
        Row(SettingsPage.PRIVACY, R.string.settings_unpair_row, R.string.sum_settings_unpair_row, keywords = R.string.kw_settings_unpair_row),
        // Updates: the controls that were under About.
        Row(SettingsPage.UPDATES, R.string.update_check, R.string.sum_update_check, keywords = R.string.kw_update_check),
        Row(SettingsPage.UPDATES, R.string.update_auto, R.string.update_auto_line, keywords = R.string.kw_update_auto),
        Row(SettingsPage.UPDATES, R.string.update_wifi, R.string.sum_update_wifi, keywords = R.string.kw_update_wifi),
        Row(SettingsPage.UPDATES, R.string.update_channel, R.string.sum_update_channel, keywords = R.string.kw_update_channel),
        Row(SettingsPage.UPDATES, R.string.update_all, R.string.update_all_line, keywords = R.string.kw_update_all),
        Row(SettingsPage.ADVANCED, R.string.setting_advanced_network, R.string.setting_advanced_network_summary, keywords = R.string.kw_setting_advanced_network),
        Row(SettingsPage.ADVANCED, R.string.trusted_networks, R.string.trusted_networks_desc, keywords = R.string.kw_trusted_networks),
        Row(SettingsPage.ADVANCED, R.string.custom_device_list, R.string.custom_devices_settings_summary, keywords = R.string.kw_custom_device_list),
        Row(SettingsPage.ADVANCED, R.string.settings_permissions, R.string.sum_settings_permissions, keywords = R.string.kw_settings_permissions),
        Row(SettingsPage.ADVANCED, R.string.surfaces_add_tiles, R.string.surfaces_add_tiles_summary, keywords = R.string.kw_surfaces_add_tiles),
        Row(SettingsPage.ADVANCED, R.string.settings_export_logs, R.string.settings_export_logs_text, keywords = R.string.kw_settings_export_logs),
        Row(SettingsPage.ADVANCED, R.string.about, R.string.sum_about, keywords = R.string.kw_about),
    ).filter { it.title != R.string.setting_advanced_network || org.desklink.mobile.BuildConfig.RELAY_ENABLED } // Helper servers are the off-LAN STUN list: with no relay, no row.

    /** Words people may look for a whole section by ("computer" finds This device, as it was called before). */
    @StringRes fun pageWords(page: SettingsPage): Int? = if (page == SettingsPage.DEVICE) R.string.kw_sg_device else null

    /** Rows and pages with their words in [deskName]'s terms (a string with no "%s" simply ignores the name). */
    fun rowsFor(page: SettingsPage, hasDesk: Boolean, computer: Boolean = true): List<Row> =
        rows.filter { it.page == page && (hasDesk || !it.needsDesk) && (computer || !it.needsComputer) }

    fun entries(context: Context, deskName: String, pages: List<SettingsPage>, hasDesk: Boolean = true, computer: Boolean = true, lacks: Set<String> = emptySet()): List<SettingsEntry> {
        // A line that wants a number ("%d devices added manually") has no words to search yet: it is left out.
        fun text(id: Int) = runCatching { context.getString(id, deskName) }.getOrDefault("")
        return pages.flatMap { page ->
            listOf(SettingsEntry(page, text(page.title), text(page.summary), pageWords(page)?.let(::text).orEmpty(), isPage = true)) +
                rowsFor(page, hasDesk, computer).map { SettingsEntry(page, text(it.title), (it.unless?.takeIf { (cap) -> cap in lacks }?.second ?: it.summary)?.let(::text)?.takeIf(String::isNotEmpty), it.keywords?.let(::text).orEmpty(), it.anchor) }
        }
    }
}

object SettingsSearch {
    /** Entries whose title or line contains every word of [query] (case-insensitive), in the index order. */
    fun search(entries: List<SettingsEntry>, query: String): List<SettingsEntry> {
        val words = query.trim().lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (words.isEmpty()) return emptyList()
        return entries.filter { e ->
            val haystack = (e.title + " " + e.summary.orEmpty() + " " + e.keywords).lowercase()
            words.all { it in haystack }
        }
    }
}
