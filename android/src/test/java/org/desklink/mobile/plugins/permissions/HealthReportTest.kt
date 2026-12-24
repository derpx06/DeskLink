/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
/** The `health`/`req` part of `desklink.permissions` (docs/HEALTH.md section 1): what this phone sends and what it keeps of a peer's. */
class HealthReportTest {
    private val none = LocalFacts(
        screen = Grant.ASK, accessibility = true, keyguardLocked = false, glide = false, clipboard = false, notifications = false,
        files = false, photos = false, contacts = false, calls = false, media = false, dndAccess = true,
        notificationListener = true, contactsPermission = true, callsPermission = true,
    )

    private fun ids(f: LocalFacts) = LocalHealth.req(f).map { (it.feature ?: "*") + ":" + it.id }

    @Test
    fun aHealthyPhoneListsNothingAndStillSaysItSpeaksHealth() {
        val r = LocalPermissions.build(none)
        assertEquals(emptyList<Health.Reported>(), r.req)
        assertEquals(Health.SCHEMA, r.health)
        assertEquals(Health.SCHEMA, r.toPacket().getInt("health"))
        assertEquals(0, r.toPacket().getJSONArray("req")!!.length())
    }

    @Test
    fun whatNobodyUsesIsReportedButIsNotAThingToDo() {
        val report = LocalHealth.req(none.copy(accessibility = false, dndAccess = false))
        assertEquals(listOf("control:service.accessibility", "dnd:os.dnd"), report.map { (it.feature ?: "*") + ":" + it.id })
        assertEquals(emptyList<Health.Reported>(), LocalHealth.forPerson(report, dndShared = false))
        assertEquals(listOf("os.dnd"), LocalHealth.forPerson(report, dndShared = true).map { it.id })
        val glide = LocalHealth.req(none.copy(accessibility = false, glide = true))
        assertEquals("asked for once, for Glide", listOf("glide"), LocalHealth.forPerson(glide, false).map { it.feature })
    }

    @Test
    fun everyUnmetRequirementIsListedWithItsFeatureReasonAndFix() {
        val sick = none.copy(
            accessibility = false, glide = true, notifications = true, media = true, contacts = true, calls = true, dndAccess = false,
            notificationListener = false, contactsPermission = false, callsPermission = false,
            health = HealthFacts(batteryExempt = false, autostartUnseen = true, notificationsOk = false),
        )
        assertEquals(
            listOf(
                "control:service.accessibility", "glide:service.accessibility", "notifications:os.listener", "media:os.listener",
                "contacts:os.contacts", "calls:os.calls", "dnd:os.dnd", "*:os.notifications", "*:power.battery", "*:power.autostart",
            ),
            ids(sick),
        )
        val first = LocalHealth.req(sick).first { it.id == "os.listener" }
        assertEquals(Health.Reason.SERVICE_OFF, first.reason)
        assertEquals(Health.Fix.OPEN_LISTENER, first.fix)
        // Every row is one the closed table knows, with exactly its reason and fix.
        LocalHealth.req(sick).forEach { r ->
            val row = Health.requirement(r.id)!!
            assertEquals(r.id, row.reason, r.reason)
            assertEquals(r.id, row.fix, r.fix)
        }
    }

    @Test
    fun aSwitchThatIsOffNeedsNothingFromAndroid() {
        assertEquals(emptyList<String>(), ids(none.copy(notifications = false, contacts = false, calls = false, notificationListener = false, contactsPermission = false)))
    }

    @Test
    fun theWireFormIsTheDesksAndRoundTrips() {
        val sick = none.copy(notifications = true, notificationListener = false, health = HealthFacts(batteryExempt = false))
        val r = LocalPermissions.build(sick)
        val packet = r.toPacket()
        val req = packet.getJSONArray("req")!!
        assertEquals(2, req.length())
        assertEquals("""{"f":"notifications","id":"os.listener","r":"service_off","fix":"open:listener"}""", req.getJSONObject(0).toString().let(::order))
        assertEquals("*", req.getJSONObject(1).getString("f"))
        val back = PermissionReport.parse(packet)!!
        assertEquals(r, back)
    }

    private fun order(s: String): String = JSONObject(s).let { o -> listOf("f", "id", "r", "fix").filter { o.has(it) }.joinToString(",", "{", "}") { "\"$it\":\"${o.getString(it)}\"" } }

    @Test
    fun theRevFollowsTheReqAndAReportWithoutHealthKeepsItsOldRev() {
        val a = PermissionReport.of(mapOf(Neutral.FILES to Grant.ON))
        val b = PermissionReport.of(mapOf(Neutral.FILES to Grant.ON), req = listOf(Health.Reported(null, "power.battery", Health.Reason.BATTERY_OPTIMISED, Health.Fix.OPEN_BATTERY)), health = 1)
        assertNotEquals(a.rev, b.rev)
        assertEquals(a.rev, PermissionReport.of(mapOf(Neutral.FILES to Grant.ON), health = 1).rev)
        val packet = a.toPacket()
        assertFalse("an old-style report adds nothing", packet.has("health") || packet.has("req"))
    }

    @Test
    fun aPeersReqIsStoredBoundedAndNeverTrustedBlindly() {
        val body = JSONObject().put("rev", "r").put("health", 1).put("grants", JSONObject().put("glide", "on")).put(
            "req",
            JSONArray()
                .put(JSONObject().put("f", "glide").put("id", "service.accessibility").put("r", "accessibility_off").put("fix", "open:accessibility"))
                .put(JSONObject().put("f", "hologram").put("id", "x"))
                .put("junk")
                .put(JSONObject().put("f", "*").put("id", "a b"))
                .put(JSONObject().put("f", "*").put("id", "future.thing").put("r", "a_new_word").put("fix", "run:rm")),
        )
        val r = PermissionReport.parse(body)!!
        assertEquals(1, r.health)
        assertEquals(2, r.req.size)
        assertEquals(Health.Reason.OTHER, r.req[1].reason)
        assertNull("an unknown fix name is no fix", r.req[1].fix)
        // Too many entries: the first 32.
        val many = JSONArray().also { a -> repeat(40) { a.put(JSONObject().put("f", "*").put("id", "e$it")) } }
        assertEquals(Health.MAX_REQ, PermissionReport.parse(JSONObject(body.toString()).put("req", many))!!.req.size)
        // An older peer's report has no health, so nothing it carries under `req` is read.
        val old = JSONObject(body.toString()).also { it.remove("health") }
        assertEquals(emptyList<Health.Reported>(), PermissionReport.parse(old)!!.req)
        assertEquals(0, PermissionReport.parse(old)!!.health)
        assertEquals(emptyList<Health.Reported>(), PermissionReport.parse(JSONObject(body.toString()).put("req", "nope"))!!.req)
    }

    @Test
    fun theStoreKeepsWhatThePeerReported() {
        PeerPermissions.clear()
        val np = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_PERMISSIONS).apply {
            this["rev"] = "r1"
            this["grants"] = JSONObject().put("glide", "on")
            this["blocked"] = JSONObject()
            this["health"] = 1
            this["req"] = JSONArray().put(JSONObject().put("f", "*").put("id", "power.battery").put("r", "battery_optimised").put("fix", "open:battery"))
        }
        PeerPermissions.put("d", PermissionReport.parse(np)!!)
        assertEquals("power.battery", PeerPermissions.get("d")!!.req.single().id)
        PeerPermissions.clear()
    }

    @Test
    fun theAttentionCountMergesWhatSeveralPhonesListOnce() {
        val battery = Health.Reported(null, "power.battery", Health.Reason.BATTERY_OPTIMISED, Health.Fix.OPEN_BATTERY)
        val glide = Health.Reported(Neutral.GLIDE, "service.accessibility", Health.Reason.ACCESSIBILITY_OFF, Health.Fix.OPEN_ACCESSIBILITY)
        val control = glide.copy(feature = Neutral.CONTROL)
        assertEquals(listOf(battery, glide, control), LocalHealth.merge(listOf(listOf(battery, glide), listOf(battery, control))))
    }

    /** Settings > Permissions: a need whose own row is on the page is not asked for a second time above it. */
    @Test fun aNeedThePageAlreadyListsIsNotListedTwice() {
        fun need(id: String) = Health.Reported.of(Health.requirement(id)!!, null)
        val needs = listOf(need("os.notifications"), need("power.battery"))
        assertEquals(emptyList<Health.Reported>(), org.desklink.mobile.ui.compose.screen.settings.notListed(needs, listOf("notifications", "battery")))
        assertEquals(listOf(needs[1]), org.desklink.mobile.ui.compose.screen.settings.notListed(needs, listOf("notifications")))
    }
}
