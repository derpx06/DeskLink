/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.plugins.permissions.FixTargets.Target
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The closed table of fixes this phone can show (docs/HEALTH.md section 2): a name picks a row, nothing else does. */
@RunWith(RobolectricTestRunner::class)
class FixTargetsTest {
    private val supported = listOf(
        "open:accessibility", "open:listener", "open:notifications", "open:battery", "open:autostart", "open:dnd",
        "grant:contacts", "grant:calls", "grant:camera", "grant:audio",
        "switch:glide", "switch:contacts", "switch:calls", "switch:media", "switch:notifications", "switch:dnd", "switch:photos",
        "switch:clipboard", "switch:control",
    )

    @Test
    fun exactlyTheseNamesHaveARowHere() {
        assertEquals(supported.toSet(), Health.Fix.entries.filter { FixTargets.plan(it) != null }.map { it.wire }.toSet())
    }

    @Test
    fun everythingElseIsThePeersOrHasNothingToOpen() {
        val rest = Health.Fix.entries.map { it.wire } - supported.toSet()
        assertTrue(rest.containsAll(listOf("open:privacy", "grant:media", "consent:screen", "portal:restart", "extension:enable", "password:set",
            "terminal:access", "install:gstreamer", "switch:screen", "switch:terminals", "switch:unlock", "switch:keepAwake", "switch:files")))
        rest.forEach { assertNull(it, FixTargets.plan(it)) }
    }

    @Test
    fun aNameOutsideTheClosedListNeverReachesAnIntent() {
        listOf(null, "", "run:rm", "open:accessibility ", "OPEN:ACCESSIBILITY", "android.settings.ACCESSIBILITY_SETTINGS", "com.evil/.Main", "http://x").forEach {
            assertNull(it, FixTargets.plan(it))
        }
    }

    @Test
    fun theRowsAreWhatTheNamesSay() {
        assertEquals(Target.LISTENER, FixTargets.plan("open:listener")!!.target)
        assertEquals(listOf(android.Manifest.permission.CAMERA), FixTargets.plan("grant:camera")!!.permissions)
        assertTrue(FixTargets.plan("grant:calls")!!.permissions.containsAll(listOf(android.Manifest.permission.CALL_PHONE, android.Manifest.permission.READ_PHONE_STATE)))
        val glide = FixTargets.plan("switch:glide")!!
        assertEquals(Target.SWITCH, glide.target)
        assertNotNull(glide.feature)
        assertEquals("glide", glide.feature!!.key)
    }

    @Test
    fun onlyControlIsSensitiveOnAPhone() {
        assertEquals(listOf("switch:control"), Health.Fix.entries.filter { FixTargets.plan(it) != null && FixTargets.sensitive(it) }.map { it.wire })
    }
}
