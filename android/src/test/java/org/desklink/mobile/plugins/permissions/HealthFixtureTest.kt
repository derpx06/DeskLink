/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.plugins.permissions.Health.Negotiated
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Health.kt against the shared fixture health.json (the desk's `permissions/health.rs` reads an identical copy). */
class HealthFixtureTest {
    private val f = JSONObject(javaClass.getResourceAsStream("/shared/health.json")!!.bufferedReader().readText())

    /** JSON text with keys sorted, so two objects compare whatever order their keys came in. */
    private fun canon(v: Any?): String = when (v) {
        is JSONObject -> v.keys().asSequence().sorted().joinToString(",", "{", "}") { "\"$it\":" + canon(v.get(it)) }
        is JSONArray -> (0 until v.length()).joinToString(",", "[", "]") { canon(v.get(it)) }
        is String -> "\"$v\""
        null -> "null"
        else -> if (v == JSONObject.NULL) "null" else v.toString()
    }

    private fun strings(a: JSONArray) = (0 until a.length()).map { a.getString(it) }

    @Test
    fun theClosedListsAreTheFixtures() {
        assertEquals(strings(f.getJSONArray("reasons")), Health.Reason.entries.map { it.wire })
        assertEquals(strings(f.getJSONArray("fixes")), Health.Fix.entries.map { it.wire })
        val rows = f.getJSONArray("requirements")
        assertEquals(rows.length(), Health.REQUIREMENTS.size)
        Health.REQUIREMENTS.forEachIndexed { i, r ->
            val row = rows.getJSONArray(i)
            assertEquals(listOf(row.getString(0), row.getString(1), row.getString(2), if (row.isNull(3)) null else row.getString(3)),
                listOf(r.id, r.kind.wire, r.reason.wire, r.fix?.wire))
        }
        assertEquals(f.getInt("maxReq"), Health.MAX_REQ)
        assertEquals(f.getInt("maxToken"), Health.MAX_TOKEN)
        assertEquals(Health.REQUIREMENTS.size, Health.REQUIREMENTS.map { it.id }.toSet().size)
        assertTrue(Health.REQUIREMENTS.all { r -> r.fix == null || r.fix in Health.Fix.entries })
        assertEquals(Health.Reason.OTHER, Health.Reason.of("a_future_word"))
        assertEquals(Neutral.BLOCKED_REASONS, Neutral.BLOCKED_REASONS.filter { Health.Reason.of(it) != Health.Reason.OTHER })
    }

    @Test
    fun wordsAreTheFixtures() {
        val words = f.getJSONObject("reasonWords")
        for (r in Health.Reason.entries) {
            assertEquals(r.wire, words.getJSONObject(r.wire).getString("here"), r.words("this computer"))
            assertEquals(r.wire, words.getJSONObject(r.wire).getString("peer"), r.words("Pixel"))
        }
        val fixWords = f.getJSONObject("fixWords")
        for (x in Health.Fix.entries) assertEquals(x.wire, fixWords.getString(x.wire), x.words)
    }

    @Test
    fun reqParseCasesAreTheFixtures() {
        val cases = f.getJSONArray("reqParse")
        for (i in 0 until cases.length()) {
            val c = cases.getJSONObject(i)
            val got = Health.reqToJson(Health.parseReq(c.opt("input")))
            assertEquals(c.getString("name"), canon(c.getJSONArray("expect")), canon(got))
        }
    }

    @Test
    fun evaluateCasesAreTheFixtures() {
        val cases = f.getJSONArray("evaluate")
        for (i in 0 until cases.length()) {
            val c = cases.getJSONObject(i)
            val negotiated = when (c.optString("negotiated", "yes")) {
                "none" -> Negotiated.NO_HANDOVER
                "missing" -> Negotiated.MISSING
                "matrix" -> Negotiated.NOT_ON_PEER
                else -> Negotiated.YES
            }
            val here = strings(c.getJSONArray("here")).map { Health.requirement(it)!! }
            val p = c.getJSONObject("peer")
            val state = Health.PeerState(Grant.of(p.optString("grant", "").ifEmpty { null }), p.optString("blocked", "").ifEmpty { null }, Health.parseReq(p.opt("req")))
            val got = Health.evaluate(c.getString("feature"), negotiated, here, state)
            val want = c.opt("expect")
            if (want == JSONObject.NULL) assertNull(c.getString("name"), got)
            else assertEquals(c.getString("name"), canon(want), canon(got?.toJson()))
        }
    }
}
