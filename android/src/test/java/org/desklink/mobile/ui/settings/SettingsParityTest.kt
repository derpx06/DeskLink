/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/**
 * The phone's Settings against the agreed list (protocol/testdata/desklink_v9/settings_rows.json): the six section titles and,
 * per section, the rows (a row is one GroupRow or DeskSwitch; the title is its first argument) in order. A section is the old
 * groups folded in order, so each section's rows are asserted as the concatenation of the group functions that build it. A row
 * added, renamed or moved to another section fails here until the contract and the computer's list are changed with it.
 */
class SettingsParityTest {
    private val root = File("src/main").takeIf { it.exists() } ?: File("desklink-mobile/src/main")

    private val strings: Map<String, String> = root.resolve("res/values").listFiles { f -> f.name.endsWith(".xml") }.orEmpty().flatMap { file ->
        Regex("""<string name="([^"]+)"[^>]*>(.*?)</string>""", RegexOption.DOT_MATCHES_ALL).findAll(file.readText())
            .map { it.groupValues[1] to it.groupValues[2].replace("\\'", "'").replace("&amp;", "&") }.toList()
    }.toMap()

    private fun english(name: String) = strings.getValue(name).replace(Regex("%\\d[$]s"), "<computer>")

    private val source = root.resolve("java/org/desklink/mobile/ui/compose/screen/settings/SettingsTab.kt").readText()

    /** The top-level arguments of the call whose "(" is at [open]. */
    private fun arguments(text: String, open: Int): List<String> {
        var depth = 0
        val out = mutableListOf<String>()
        val current = StringBuilder()
        var i = open
        while (true) {
            val c = text[i]
            if (c in "([{") depth++
            if (c in ")]}") {
                depth--
                if (depth == 0) { out += current.toString(); return out }
            }
            if (c == ',' && depth == 1) { out += current.toString(); current.clear() } else if (!(i == open)) current.append(c)
            i++
        }
    }

    /** The rows of a section: those of each group function that builds it, in order. */
    private fun section(vararg functions: String): List<String> = functions.flatMap(::rows)

    private fun rows(function: String): List<String> {
        val start = source.indexOf("fun $function(")
        val body = source.substring(start, source.indexOf("\nprivate fun ", start + 1).takeIf { it > 0 } ?: source.length)
        return Regex("""\b(GroupRow|DeskSwitch|UnpairRow|GalleryRows|SoundRows)\(""").findAll(body).flatMap { call ->
            if (call.groupValues[1] == "UnpairRow") return@flatMap listOf(english("settings_unpair_row"))
            // GalleryRows is its own function: the switch, then the two folders it watches.
            if (call.groupValues[1] == "GalleryRows") return@flatMap listOf("settings_gallery_send", "settings_gallery_screenshots", "settings_gallery_camera").map(::english)
            // SoundRows is Home's Sound sheet too: the computer's sound here, this device's there, its microphone.
            if (call.groupValues[1] == "SoundRows") return@flatMap listOf("settings_desk_sound", "sound_phone_there", "sound_phone_mic").map(::english)
            val args = arguments(body, call.range.last)
            val title = args.getOrNull(if (call.groupValues[1] == "DeskSwitch") 3 else 0) ?: return@flatMap emptyList()
            listOfNotNull(Regex("""R\.string\.(\w+)""").find(title)?.let { english(it.groupValues[1]) })
        }.toList()
    }

    private fun groupTitles(): List<String> =
        Regex("""\w+\("(\w+)", R\.string\.(\w+),""").findAll(source.substringAfter("enum class SettingsPage").substringBefore("companion object")).map { english(it.groupValues[2]) }.toList()

    @Test
    fun theSectionTitlesAreTheComputersSixInOrder() {
        assertEquals(listOf("This device", "Sharing", "Screen and control", "Privacy and security", "Updates", "Advanced"), groupTitles())
    }

    @Test
    fun eachSectionHoldsTheRowsTheContractGivesIt() {
        assertEquals(
            listOf(
                "Device name", "Connect on startup", "Keep <computer> awake while connected", "Pair another device", "Show pairing code", "Your devices", // was Connection; the last two are phone-only (any-to-any pairing)
                "Style", "Use wallpaper colours", // was Appearance
                "Always-on notification", // was Notifications
            ),
            section("ConnectionGroup", "AppearanceGroup", "AlwaysOnGroup"),
        )
        assertEquals(
            listOf(
                "Send this device's notifications to <computer>", "Choose apps", "<computer> shows them", "Show private contents on <computer>",
                "Show <computer>'s notifications here", "Command alerts", "Show ongoing items on <computer>", "Share Do Not Disturb with <computer>", "Select a ringtone",
            ),
            rows("NotificationsGroup"),
        )
        assertEquals(
            listOf("Share this device's clipboard", "Offer to send copied text to <computer>", "Receive <computer>'s clipboard", "Send clipboard to <computer>"),
            rows("ClipboardGroup").filter { !it.startsWith("Last sent") && !it.startsWith("Nothing sent") && !it.startsWith("Not ") },
        )
        assertEquals(listOf("Calls on <computer>", "Show caller on <computer>"), rows("CallsGroup"))
        assertEquals(
            listOf("Play <computer>'s sound here", "Play this device's sound on <computer>", "Use as <computer>'s microphone", "Let <computer> play sound here", "<computer> may use the microphone without asking", "Show this device's media on <computer>"),
            rows("SoundGroup"),
        )
        assertEquals(
            listOf("Bucket with <computer>", "Downloads folder", "Use the Downloads folder again", "Send new screenshots and photos to <computer>", "Screenshots folder", "Camera folder", "Share contacts with <computer>"),
            rows("FilesGroup"),
        )
        // Sharing is those five, in this order (the contract's Sharing section, row for row).
        assertEquals(
            listOf(
                "Send this device's notifications to <computer>", "Choose apps", "<computer> shows them", "Show private contents on <computer>",
                "Show <computer>'s notifications here", "Command alerts", "Show ongoing items on <computer>", "Share Do Not Disturb with <computer>", "Select a ringtone",
                "Share this device's clipboard", "Offer to send copied text to <computer>", "Receive <computer>'s clipboard", "Send clipboard to <computer>",
                "Calls on <computer>", "Show caller on <computer>",
                "Play <computer>'s sound here", "Play this device's sound on <computer>", "Use as <computer>'s microphone", "Let <computer> play sound here", "<computer> may use the microphone without asking", "Show this device's media on <computer>",
                "Bucket with <computer>", "Downloads folder", "Use the Downloads folder again", "Send new screenshots and photos to <computer>", "Screenshots folder", "Camera folder", "Share contacts with <computer>",
            ),
            section("NotificationsGroup", "ClipboardGroup", "CallsGroup", "SoundGroup", "FilesGroup").filter { !it.startsWith("Last sent") && !it.startsWith("Nothing sent") && !it.startsWith("Not ") },
        )
        assertEquals(listOf("Let <computer> control this device", "Pointer speed", "Reverse scroll direction"), rows("ControlGroup"))
        assertEquals(
            listOf("Ask before terminal and screen access", "Fingerprint before terminals", "Unlock with this device", "Encryption", "Privacy policy", "Unpair <computer>…"),
            rows("PrivacyGroup"),
        )
        assertEquals(
            listOf(
                "Something stopped. Tap to restart", "Helper servers",
                "Trusted networks", "Add a computer by address", "Permissions", "Quick Settings tiles", "Export DeskLink logs", "About",
            ),
            rows("AdvancedGroup").filter { it != "Style" },
        )
    }

    @Test
    fun theUpdatesSectionHoldsTheUpdateControls() {
        val controls = root.resolve("java/org/desklink/mobile/ui/compose/update/UpdatesSettings.kt").readText()
        // Each title is a row of UpdatesSettings.kt (the check row's title changes with its state; the idle one is "Check for updates").
        listOf("update_check", "update_auto", "update_wifi", "update_channel", "update_all").forEach { assertEquals("$it is a row of the controls", true, "R.string.$it" in controls) }
        assertEquals(
            listOf("Check for updates", "Check automatically", "Only on Wi-Fi", "Update channel", "All versions"),
            listOf("update_check", "update_auto", "update_wifi", "update_channel", "update_all").map { strings.getValue(it) },
        )
        // The page shows them, and About does not any more.
        assertEquals(true, "SettingsPage.UPDATES -> updates()" in source)
        assertEquals(false, "updates = {" in root.resolve("java/org/desklink/mobile/ui/MainActivity.kt").readText().substringAfter("private fun AboutRoute").substringBefore("// ---- results"))
    }

    @Test
    fun unpairIsTheLastRowOfPrivacyAndSecurity() {
        assertEquals("Unpair <computer>…", rows("PrivacyGroup").last())
    }

    // The desk's own list (workspace protocol/testdata/desklink_v9/settings_rows.json, copied here).
    private val desk = org.json.JSONObject(javaClass.getResourceAsStream("/shared/settings_rows.json")!!.bufferedReader().readText()).getJSONArray("groups")
    // The function(s) of SettingsTab.kt behind each section of the contract, in the contract's order (Updates is UpdatesSettings.kt).
    private val phoneGroups = listOf(
        listOf("ConnectionGroup", "AppearanceGroup", "AlwaysOnGroup"),
        listOf("NotificationsGroup", "ClipboardGroup", "CallsGroup", "SoundGroup", "FilesGroup"),
        listOf("ControlGroup"), listOf("PrivacyGroup"), emptyList(), listOf("AdvancedGroup"),
    )

    private fun phoneRowsOf(i: Int): List<String> =
        if (phoneGroups[i].isEmpty()) listOf("update_check", "update_auto", "update_wifi", "update_channel", "update_all").map { strings.getValue(it) } else section(*phoneGroups[i].toTypedArray())

    @Test
    fun theComputersSectionsAreThePhonesSectionsInTheSameOrder() {
        assertEquals((0 until desk.length()).map { desk.getJSONObject(it).getString("title") }, groupTitles())
    }

    // Rows the desk marks as its own (no counterpart here) are not on the phone.
    @Test
    fun theRowsTheDeskMarksAsItsOwnAreNotOnThePhone() {
        for (i in 0 until desk.length()) {
            val only = desk.getJSONObject(i).optJSONArray("deskOnlyRows") ?: continue
            val phoneRows = phoneRowsOf(i)
            for (j in 0 until only.length()) {
                assertEquals(only.getString(j), false, only.getString(j) in phoneRows)
            }
        }
    }

    @Test
    fun theRowsTheContractCallsTheSameAreTheSameWordsOnBothAndUnpairIsLastOnBoth() {
        val same = mapOf(
            "Sharing" to listOf("Command alerts", "Bucket with {phone}", "Downloads folder"),
            "Privacy and security" to listOf("Ask before terminal and screen access", "Unpair {phone}…"), "This device" to listOf("Style"),
            "Updates" to listOf("Check for updates", "Check automatically", "Update channel", "All versions"),
        )
        for (i in 0 until desk.length()) {
            val group = desk.getJSONObject(i)
            val title = group.getString("title")
            val phoneRows = phoneRowsOf(i)
            same[title]?.forEach { row -> assertEquals("$title: $row", true, row.replace("{phone}", "<computer>") in phoneRows) }
        }
        val deskPrivacy = desk.getJSONObject(3).getJSONArray("rows")
        assertEquals(deskPrivacy.getString(deskPrivacy.length() - 1).replace("{phone}", "<computer>"), rows("PrivacyGroup").last())
    }
}
