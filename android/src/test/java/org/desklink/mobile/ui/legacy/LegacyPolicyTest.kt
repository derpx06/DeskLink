/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.legacy

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * What the legacy sweep must not undo (source scans, like the other policy tests): one toast helper, no system dialog builders,
 * no XML toolbar shells, and the consent pop-ups keep their tap protection.
 */
class LegacyPolicyTest {
    private val main = File("src/main/java")
    private val sources = main.walkTopDown().filter { it.isFile && (it.extension == "kt" || it.extension == "java") }.toList()
    private fun text(path: String) = File(main, "org/desklink/mobile/$path").readText()

    @Test fun everyToastGoesThroughTheHelper() {
        val offenders = sources.filter { it.name != "DeskToast.kt" && "Toast.makeText" in it.readText() }
        assertTrue("the helper's `system` entry point is the one real toast", "Toast.makeText" in text("ui/compose/components/DeskToast.kt"))
        assertEquals("Toast.makeText only inside DeskToast.kt (its `system` entry point keeps the system-level ones): $offenders", emptyList<File>(), offenders)
    }

    @Test fun noSystemAlertDialogIsBuiltAnymore() {
        val offenders = sources.filter { f ->
            val t = f.readText()
            "AlertDialog.Builder" in t || "MaterialAlertDialogBuilder" in t
        }
        assertEquals("dialogs are DeskDialog cards: $offenders", emptyList<File>(), offenders)
    }

    @Test fun consentPopUpsKeepTheirTapProtection() {
        for (path in listOf("plugins/screen/ScreenAskActivity.kt", "plugins/audio/PhoneAudioActivity.kt")) {
            val t = text(path)
            assertTrue("$path: protectTouches", "protectTouches = true" in t)
            assertTrue("$path: armed delay", "rememberArmed()" in t && "enabled = armed" in t)
        }
        assertTrue("the fragments' card", "filterTouchesWhenObscured = true" in text("ui/compose/components/AlertDialogCompose.kt") && "enabled = armed" in text("ui/compose/components/AlertDialogCompose.kt"))
        val sheets = text("ui/compose/components/SheetDialogs.kt")
        for (name in listOf("ShareContactsDialog", "TilePickerDialog")) {
            val body = sheets.substringAfter("fun $name(").substringBefore("\n}\n")
            assertTrue("$name: protectTouches and armed", "protectTouches = true" in body && "rememberArmed()" in body)
        }
    }

    @Test fun noScreenStillUsesTheXmlToolbar() {
        val users = sources.filter { "toolbar_layout" in it.readText() || "setSupportActionBar" in it.readText() }
        // Find My Phone is rebuilt by its own branch (the call-style ring screen).
        assertEquals(listOf("FindMyPhoneActivity.java"), users.map { it.name })
    }
}
