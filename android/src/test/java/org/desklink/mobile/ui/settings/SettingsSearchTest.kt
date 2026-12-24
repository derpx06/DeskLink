/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.settings

import org.desklink.mobile.ui.compose.screen.settings.SettingsEntry
import org.desklink.mobile.ui.compose.screen.settings.SettingsIndex
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.screen.settings.SettingsSearch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The Settings search index against the rows SettingsTab.kt builds: a row on a page that the search cannot find (or an index row
 * with no row behind it) fails here. Also pins that every row title the page had before the redesign is still present.
 */
class SettingsSearchTest {
    private val root = File("src/main").takeIf { it.exists() } ?: File("desklink-mobile/src/main")
    private val source = root.resolve("java/org/desklink/mobile/ui/compose/screen/settings/SettingsTab.kt").readText()
    private val index = root.resolve("java/org/desklink/mobile/ui/compose/screen/settings/SettingsSearch.kt").readText()

    private fun arguments(text: String, open: Int): List<String> {
        var depth = 0
        val out = mutableListOf<String>()
        val current = StringBuilder()
        var i = open
        while (true) {
            val c = text[i]
            if (c in "([{") depth++
            if (c in ")]}") { depth--; if (depth == 0) { out += current.toString(); return out } }
            if (c == ',' && depth == 1) { out += current.toString(); current.clear() } else if (i != open) current.append(c)
            i++
        }
    }

    // The six sections and the group functions of SettingsTab.kt that build each, in page order (Updates is UpdatesSettings.kt, below).
    private val groups = mapOf(
        "DEVICE" to listOf("ConnectionGroup", "AppearanceGroup", "AlwaysOnGroup"),
        "SHARING" to listOf("NotificationsGroup", "ClipboardGroup", "CallsGroup", "SoundGroup", "FilesGroup"),
        "CONTROL" to listOf("ControlGroup"), "PRIVACY" to listOf("PrivacyGroup"), "ADVANCED" to listOf("AdvancedGroup"),
    )

    private fun rowsOf(function: String): List<String> {
        val start = source.indexOf("fun $function(")
        val body = source.substring(start, source.indexOf("\nprivate fun ", start + 1).takeIf { it > 0 } ?: source.length)
        return Regex("""\b(GroupRow|DeskSwitch|UnpairRow|GalleryRows|SoundRows)\(""").findAll(body).flatMap { call ->
            when (call.groupValues[1]) {
                "SoundRows" -> return@flatMap listOf("settings_desk_sound", "sound_phone_there", "sound_phone_mic")
                "UnpairRow" -> return@flatMap listOf("settings_unpair_row")
                "GalleryRows" -> return@flatMap listOf("settings_gallery_send", "settings_gallery_screenshots", "settings_gallery_camera")
            }
            val args = arguments(body, call.range.last)
            val title = args.getOrNull(if (call.groupValues[1] == "DeskSwitch") 3 else 0) ?: return@flatMap emptyList()
            listOfNotNull(Regex("""R\.string\.(\w+)""").find(title)?.groupValues?.get(1))
        }.filter { it != "feature_stopped_title" }.toList() // shown only after a crash
    }

    private fun indexed(page: String) =
        Regex("""Row\(SettingsPage\.$page, R\.string\.(\w+)""").findAll(index).map { it.groupValues[1] }.toList()

    @Test fun everyRowOfEveryPageIsInTheSearchIndex() {
        groups.forEach { (page, functions) -> assertEquals(page, functions.flatMap(::rowsOf), indexed(page)) }
    }

    @Test fun theUpdateControlsAreInTheIndexAndInTheControls() {
        assertEquals(listOf("update_check", "update_auto", "update_wifi", "update_channel", "update_all"), indexed("UPDATES"))
        val controls = root.resolve("java/org/desklink/mobile/ui/compose/update/UpdatesSettings.kt").readText()
        indexed("UPDATES").forEach { assertTrue("$it is a row of UpdatesSettings", "R.string.$it" in controls) }
    }

    /** The parts of Sharing a link can land on: each row says which part it is in, and each part is a header of the page. */
    @Test fun everySharingRowNamesItsPartOfThePage() {
        val parts = mapOf(
            "notifications" to listOf("settings_phone_notifications", "sg_choose_apps", "settings_desk_shows_notifications", "settings_private_notifications", "settings_desk_notifications_here", "settings_command_alerts", "settings_activity_on", "settings_dnd_share", "select_ringtone"),
            "clipboard" to listOf("settings_phone_clipboard", "settings_clipboard_offer", "settings_desk_clipboard", "home_send_clipboard"),
            "calls" to listOf("settings_calls_on", "settings_show_caller"),
            "sound" to listOf("settings_desk_sound", "sound_phone_there", "sound_phone_mic", "settings_desk_may_play", "settings_mic_consent", "settings_phone_media"),
            "files" to listOf("settings_bucket_with", "settings_downloads_folder", "sg_files_default_folder", "settings_gallery_send", "settings_gallery_screenshots", "settings_gallery_camera", "settings_contacts_share"),
        )
        val rows = Regex("""Row\(SettingsPage\.SHARING, R\.string\.(\w+).*?anchor = "(\w+)"\)""").findAll(index).map { it.groupValues[1] to it.groupValues[2] }.toList()
        assertEquals(parts.flatMap { (part, ids) -> ids.map { it to part } }, rows)
        parts.keys.forEach { assertTrue("$it is anchored on the page", "Anchored(\"$it\"" in source) }
    }

    /** Every row the ten old pages had (each now under one of the six sections): none was dropped in the regroup. */
    @Test fun theRowsThePagesHadBeforeAreStillThereUnderTheirNewSection() {
        val old = mapOf(
            "DEVICE" to "settings_phone_name settings_connect_on_startup settings_keep_awake home_pair_another settings_theme setting_dynamic_colors setting_persistent_notification_oreo",
            "SHARING" to "settings_phone_notifications sg_choose_apps settings_desk_shows_notifications settings_private_notifications settings_desk_notifications_here " +
                "settings_command_alerts settings_activity_on settings_dnd_share select_ringtone settings_phone_clipboard settings_clipboard_offer settings_desk_clipboard " +
                "home_send_clipboard settings_calls_on settings_show_caller settings_desk_sound settings_desk_may_play settings_mic_consent settings_phone_media " +
                "settings_bucket_with settings_downloads_folder sg_files_default_folder settings_gallery_send settings_gallery_screenshots settings_gallery_camera settings_contacts_share",
            "CONTROL" to "settings_glide mousepad_sensitivity_settings_title mousepad_scroll_direction_title",
            "PRIVACY" to "settings_session_password settings_session_gate settings_unlock_nearby device_encryption privacy_policy settings_unpair_row",
            "ADVANCED" to "setting_advanced_network trusted_networks custom_device_list settings_permissions surfaces_add_tiles settings_export_logs about",
        )
        old.forEach { (page, ids) -> assertEquals(page, ids.split(" "), indexed(page).filter { it in ids.split(" ") }) }
        assertEquals(49, old.values.sumOf { it.split(" ").size })
    }

    @Test fun searchNeedsEveryWordAndIgnoresCase() {
        val p = SettingsPage.SHARING
        val entries = listOf(SettingsEntry(p, "Share this device's clipboard", "Copies go to arch-desk"), SettingsEntry(p, "Pointer speed"))
        assertEquals(listOf(entries[0]), SettingsSearch.search(entries, "CLIPBOARD arch"))
        assertEquals(listOf(entries[1]), SettingsSearch.search(entries, "  speed "))
        assertTrue(SettingsSearch.search(entries, "clipboard speed").isEmpty())
        assertTrue(SettingsSearch.search(entries, "   ").isEmpty())
    }

    @Test fun rowsThatExistOnlyWithAComputerAreNotSearchableWithout() {
        fun titles(hasDesk: Boolean) = SettingsPage.entries.flatMap { page -> SettingsIndex.rowsFor(page, hasDesk) }.map { it.title }
        val keepAwake = org.desklink.mobile.R.string.settings_keep_awake
        assertTrue(keepAwake in titles(true))
        assertTrue(keepAwake !in titles(false))
        assertTrue("phone-only rows stay", org.desklink.mobile.R.string.settings_phone_name in titles(false))
    }

    /**
     * No build has a row that turns the relay or TURN on or off, or sets their servers: BuildConfig.RELAY_ENABLED in code is
     * the only control. Read from the settings sources, so it holds whatever the switch is set to.
     */
    @Test fun noSettingsRowControlsTheRelayOrTurn() {
        val ui = root.resolve("java/org/desklink/mobile/ui").walk().filter { it.extension == "kt" }.map { it.readText() }.joinToString("\n")
        for (key in listOf("RelaySettings.KEY_ENABLED", "RelaySettings.KEY_URL", "RelaySettings.KEY_USE_TURN", "RelaySettings.KEY_FORCE", "KEY_WEBRTC_TURN_SERVERS_PREFERENCE", "DeskSettingsPlugin.RELAY")) {
            assertTrue("$key is not touched by the UI", key !in ui)
        }
        for (page in groups.values.flatten()) assertTrue("$page has no relay row", rowsOf(page).none { "relay" in it || "use_turn" in it || "turn_servers" in it })
    }

    // English text of every string, as the app shows it ('\'' unescaped; "%1$s" is the computer's name).
    private val strings: Map<String, String> by lazy {
        // strings_update.xml too: the update rows' titles live there.
        listOf("res/values/strings.xml", "res/values/strings_ui.xml", "res/values/strings_update.xml").flatMap { path ->
            Regex("""<string name="(\w+)"[^>]*>(.*?)</string>""", RegexOption.DOT_MATCHES_ALL).findAll(root.resolve(path).readText()).map {
                it.groupValues[1] to it.groupValues[2].replace("\\'", "'").replace("\\\"", "\"").replace("%1\$s", "arch-desk")
            }.toList()
        }.toMap()
    }

    private class Indexed(val page: String, val title: String, val summary: String?, val keywords: String?)

    private val indexRows: List<Indexed> by lazy {
        Regex("""Row\(SettingsPage\.(\w+), R\.string\.(\w+)(?:, R\.string\.(\w+))?.*?keywords = R\.string\.(\w+)""").findAll(index).map {
            Indexed(it.groupValues[1], it.groupValues[2], it.groupValues[3].ifEmpty { null }, it.groupValues[4])
        }.toList()
    }

    private fun entries() = indexRows.map { row ->
        SettingsEntry(SettingsPage.valueOf(row.page), strings.getValue(row.title), row.summary?.let(strings::getValue), row.keywords?.let(strings::getValue).orEmpty())
    }

    @Test fun everyRowSaysWhatItDoesAndHasWordsToBeFoundBy() {
        assertTrue(indexRows.size >= 53)
        // Every Row( of the index was read (a row with no keywords would be skipped by the pattern above).
        assertEquals(Regex("""Row\(SettingsPage\.""").findAll(index).count(), indexRows.size)
        for (row in indexRows) {
            assertTrue("${row.title} has a line", !row.summary?.let(strings::get).isNullOrBlank())
            assertTrue("${row.title} has search words", (row.keywords?.let(strings::get) ?: "").split(" ").count { it.isNotBlank() } >= 2)
        }
    }

    @Test fun searchFindsEverySettingByItsTitleAndByTheWordsPeopleUse() {
        val entries = entries()
        for (e in entries) assertTrue("${e.title} by its title", e in SettingsSearch.search(entries, e.title))
        val synonyms = mapOf(
            "battery" to "settings_keep_awake", "notifications" to "settings_phone_notifications", "lock" to "settings_unlock_nearby",
            "unlock" to "settings_unlock_nearby", "files" to "settings_downloads_folder", "folder" to "settings_downloads_folder",
            "download location" to "settings_downloads_folder", "keyboard" to "settings_glide", "mouse" to "settings_glide",
            "trackpad" to "mousepad_sensitivity_settings_title", "screen" to "settings_session_gate", "share screen" to "settings_session_gate",
            "dark mode" to "settings_theme", "sound" to "settings_desk_sound", "microphone" to "settings_mic_consent",
            "password" to "settings_session_password", "pair" to "home_pair_another", "update" to "update_check", "beta" to "update_channel", "unpair" to "settings_unpair_row",
            "forget" to "settings_unpair_row", "rename" to "settings_phone_name", "startup" to "settings_connect_on_startup",
            "start at login" to "settings_connect_on_startup", "privacy" to "privacy_policy", "permissions" to "settings_permissions",
        )
        for ((query, title) in synonyms) {
            val found = SettingsSearch.search(entries, query).map { it.title }
            assertTrue("\"$query\" finds ${strings[title]} (found $found)", strings.getValue(title) in found)
        }
    }

    /**
     * No English string a person reads uses a word only a developer knows. Searched-only keywords (kw_), strings not
     * for translation, the widgets' (their own owner) and the upstream credits are not read here.
     */
    @Test fun noUserStringIsJargon() {
        val jargon = listOf(
            "webrtc", "sdp", "pty", "tls", "ssl", "certificate", "certificates", "payload", "handshake", "daemon", "portal", "gstreamer",
            "pipewire", "codec", "bitrate", "ssrc", "mime", "uri", "ip address", "socket", "packet", "packets", "protocol", "mdns", "udp",
            "tcp", "d bus", "dbus", "xdg", "stun", "peer", "backend", "json", "hostname", "subnet", "ipv4", "ipv6", "plugin", "plugins",
            "signaling", "handover", "logind", "mpris", "encoder", "decoder", "vp8", "h 264", "rtp", "uuid", "websocket", "mib", "kib", "sha256",
        )
        val caps = listOf("ICE", "TURN", "LAN", "IP", "URL", "API")
        fun words(text: String) = " " + text.map { if (it.isLetterOrDigit()) it else ' ' }.joinToString("").split(Regex("\\s+")).filter(String::isNotEmpty).joinToString(" ") + " "
        val found = mutableListOf<String>()
        for (path in listOf("res/values/strings.xml", "res/values/strings_ui.xml")) {
            Regex("""<(string|item)(?=[\s>])( name="(\w+)")?([^>]*)>(.*?)</\1>""", RegexOption.DOT_MATCHES_ALL).findAll(root.resolve(path).readText()).forEach { m ->
                val name = m.groupValues[3]
                if ("translatable=\"false\"" in m.groupValues[4] || name.startsWith("kw_") || name.startsWith("widget_") || name.endsWith("_task")) return@forEach
                val text = m.groupValues[5]
                val lower = words(text.lowercase())
                val hit = jargon.firstOrNull { " $it " in lower } ?: caps.firstOrNull { " $it " in words(text) }
                if (hit != null) found += "$name [$hit]: $text"
            }
        }
        assertTrue("jargon in user strings:\n" + found.joinToString("\n"), found.isEmpty())
    }
}
