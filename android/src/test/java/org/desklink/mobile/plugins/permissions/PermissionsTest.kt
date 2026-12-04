/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PermissionsTest {
    // ---- the vocabulary is the shared fixture's ----

    @Test
    fun theVocabularyIsTheSharedFixtures() {
        assertEquals(PermissionsFixture.strings("keys"), Neutral.KEYS)
        assertEquals(PermissionsFixture.strings("states"), Grant.entries.map { it.wire })
        assertEquals(PermissionsFixture.strings("blockedReasons"), Neutral.BLOCKED_REASONS)
        assertEquals(PermissionsFixture.map("legacyToNeutral"), Neutral.LEGACY_TO_NEUTRAL)
        assertEquals("off", PermissionsFixture.json.getString("missingKeyReads"))
        assertTrue(PermissionsFixture.json.getBoolean("unknownKeysAreIgnored"))
    }

    @Test
    fun everyNeutralKeyAndEveryLegacyKeyIsKnownAndTheLegacyAskNamesRoundTrip() {
        Neutral.KEYS.forEach { assertEquals(it, Neutral.fromWire(it)) }
        Neutral.LEGACY_TO_NEUTRAL.forEach { (legacy, neutral) -> assertEquals(neutral, Neutral.fromWire(legacy)) }
        assertNull(Neutral.fromWire("nonsense"))
        // What an older desk is asked for: the names of asks.json toDesk, back to the neutral key.
        listOf("terminalAccess", "unlockNearby", "galleryAccepted", "keepAwakeAllowed", "dndSync", "glide", "control").forEach { legacy ->
            val neutral = Neutral.fromWire(legacy)!!
            assertEquals(legacy, Neutral.legacyAskKey(neutral))
        }
        assertEquals("keys with no older name are their own", "screen", Neutral.legacyAskKey("screen"))
    }

    @Test
    fun theProtocolConstantIsTheFixturesPacketType() {
        assertEquals("desklink.permissions", DeskLinkProtocol.PACKET_TYPE_PERMISSIONS)
    }

    // ---- parsing a peer's report ----

    private fun body(json: String) = JSONObject(json)

    @Test
    fun theFixturesExampleReportIsRead() {
        val example = PermissionsFixture.json.getJSONObject("examples").getJSONObject("report")
        val report = PermissionReport.parse(example)!!
        assertEquals("r1", report.rev)
        assertEquals(Grant.ASK, report.grantOf(Neutral.SCREEN))
        assertEquals(Grant.ON, report.grantOf(Neutral.CLIPBOARD))
        assertEquals(Grant.ON, report.grantOf(Neutral.MEDIA))
        assertEquals(Grant.OFF, report.grantOf(Neutral.CONTROL))
        assertEquals(Neutral.ACCESSIBILITY_OFF, report.blockedReason(Neutral.CONTROL))
    }

    @Test
    fun aBlockedKeyReadsAsOffWhateverItsGrantSays() {
        val example = PermissionsFixture.json.getJSONObject("examples").getJSONObject("blockedReadsAsOff")
        val report = PermissionReport.parse(example)!!
        assertEquals(Grant.of(example.getString("effectiveGrant")), report.grantOf(Neutral.CONTROL))
    }

    @Test
    fun missingKeysReadOffUnknownKeysAreIgnoredAndAnUnknownStateReadsOff() {
        val report = PermissionReport.parse(body("""{"rev":"x","grants":{"clipboard":"on","hologram":"on","files":"maybe","glide":5},"blocked":{"hologram":"locked"}}"""))!!
        assertEquals(Grant.ON, report.grantOf(Neutral.CLIPBOARD))
        Neutral.KEYS.filter { it != Neutral.CLIPBOARD }.forEach { assertEquals(it, Grant.OFF, report.grantOf(it)) }
        assertEquals(mapOf(Neutral.CLIPBOARD to Grant.ON), report.grants)
        assertTrue("an unknown key is no blocked key either", report.blocked.isEmpty())
    }

    @Test
    fun aBlockedReasonOutsideTheClosedSetStillBlocks() {
        val report = PermissionReport.parse(body("""{"grants":{"control":"on"},"blocked":{"control":"cosmic_rays"}}"""))!!
        assertEquals(Grant.OFF, report.grantOf(Neutral.CONTROL))
        assertEquals(Neutral.NOT_SUPPORTED, report.blockedReason(Neutral.CONTROL))
    }

    @Test
    fun aMissingRevIsComputedFromTheContent() {
        val a = PermissionReport.parse(body("""{"grants":{"files":"on"}}"""))!!
        val b = PermissionReport.parse(body("""{"grants":{"files":"on"}}"""))!!
        val c = PermissionReport.parse(body("""{"grants":{"files":"off"}}"""))!!
        assertTrue(a.rev.isNotEmpty())
        assertEquals(a.rev, b.rev)
        assertNotEquals(a.rev, c.rev)
    }

    @Test
    fun aMalformedReportIsIgnored() {
        assertNull("no body", PermissionReport.parse(null as JSONObject?))
        assertNull("no grants", PermissionReport.parse(body("""{"rev":"x"}""")))
        assertNull("grants is not an object", PermissionReport.parse(body("""{"rev":"x","grants":"on"}""")))
        assertNull("a rev that is not a string", PermissionReport.parse(body("""{"rev":{"a":1},"grants":{}}""")))
        assertNull("a rev too long", PermissionReport.parse(body("""{"rev":"${"r".repeat(PermissionReport.MAX_REV_LENGTH + 1)}","grants":{}}""")))
        val many = JSONObject().also { o -> repeat(PermissionReport.MAX_ENTRIES + 1) { o.put("k$it", "on") } }
        assertNull("too many grants", PermissionReport.parse(JSONObject().put("grants", many)))
        assertNull("too many blocked", PermissionReport.parse(JSONObject().put("grants", JSONObject()).put("blocked", many)))
        // The packet form too.
        assertNull(PermissionReport.parse(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS)))
    }

    // ---- our own report on the wire ----

    @Test
    fun aReportSurvivesItsPacket() {
        val report = PermissionReport.of(
            mapOf(Neutral.SCREEN to Grant.ASK, Neutral.CONTROL to Grant.ON, Neutral.FILES to Grant.OFF),
            mapOf(Neutral.CONTROL to Neutral.LOCKED),
        )
        val packet = report.toPacket()
        assertEquals(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS, packet.type)
        assertEquals(report.rev, packet.getString("rev"))
        assertEquals(report, PermissionReport.parse(packet))
    }

    @Test
    fun theRevChangesOnlyWhenTheContentDoes() {
        val a = PermissionReport.of(mapOf(Neutral.FILES to Grant.ON, Neutral.SCREEN to Grant.ASK), mapOf(Neutral.CONTROL to Neutral.LOCKED))
        val sameOtherOrder = PermissionReport.of(linkedMapOf(Neutral.SCREEN to Grant.ASK, Neutral.FILES to Grant.ON), mapOf(Neutral.CONTROL to Neutral.LOCKED))
        assertEquals(a.rev, sameOtherOrder.rev)
        assertNotEquals(a.rev, PermissionReport.of(mapOf(Neutral.FILES to Grant.OFF, Neutral.SCREEN to Grant.ASK), mapOf(Neutral.CONTROL to Neutral.LOCKED)).rev)
        assertNotEquals("a reason is content", a.rev, PermissionReport.of(a.grants, mapOf(Neutral.CONTROL to Neutral.ACCESSIBILITY_OFF)).rev)
        assertNotEquals("blocked is not a grant", PermissionReport.of(mapOf(Neutral.CONTROL to Grant.OFF)).rev, PermissionReport.of(emptyMap(), mapOf(Neutral.CONTROL to Neutral.LOCKED)).rev)
        assertTrue(a.rev.length <= PermissionReport.MAX_REV_LENGTH)
    }

    @Test
    fun anOlderPeersUngatedKeysReadOnAndEverythingElseItDoesNotSayReadsOff() {
        val legacy = PermissionReport.of(mapOf(Neutral.TERMINALS to Grant.OFF), legacy = true)
        assertEquals(Grant.ON, legacy.grantOf(Neutral.SCREEN))
        assertEquals(Grant.ON, legacy.grantOf(Neutral.FILES))
        assertEquals(Grant.OFF, legacy.grantOf(Neutral.TERMINALS))
        assertEquals(Grant.OFF, legacy.grantOf(Neutral.CONTROL))
        val native = PermissionReport.of(emptyMap())
        assertEquals("a new peer that says nothing allows nothing", Grant.OFF, native.grantOf(Neutral.FILES))
    }
}
