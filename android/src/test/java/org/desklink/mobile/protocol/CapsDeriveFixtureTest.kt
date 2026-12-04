/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.protocol

import org.desklink.mobile.protocol.desklinkv9.Caps
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** `shared/caps_derive.json`: what Caps.local says for a phone or tablet must equal the desk's derivation. Desktop cases are the desk's own. */
class CapsDeriveFixtureTest {
    private fun JSONArray.strings() = (0 until length()).map { getString(it) }.toSet()

    @Test
    fun phoneAndTabletCasesAgreeWithTheDesk() {
        val text = javaClass.getResourceAsStream("/shared/caps_derive.json")!!.bufferedReader().readText()
        val cases = JSONObject(text).getJSONArray("cases")
        var checked = 0
        for (i in 0 until cases.length()) {
            val c = cases.getJSONObject(i)
            if (c.getString("kind") != "phone" && c.getString("kind") != "tablet") continue // desktop kind: derived by the desk only
            val expected = c.getJSONArray("expectedCaps").strings().toMutableSet()
            // Android always lists bucket.vv2; the fixture says whether a current build does.
            val actual = Caps.local(c.getJSONArray("incoming").strings(), c.getJSONArray("outgoing").strings()).toMutableSet()
            if (c.getBoolean("sendsBucketVv2")) {
                assertTrue(c.getString("name"), Caps.BUCKET_VV2 in actual)
            }
            actual -= Caps.BUCKET_VV2
            assertEquals(c.getString("name"), expected.toSortedSet(), actual.toSortedSet())
            checked++
        }
        assertTrue(checked >= 4)
    }
}
