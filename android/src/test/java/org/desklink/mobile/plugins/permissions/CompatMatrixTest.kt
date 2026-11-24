/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.DeviceType
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** Every cell of `shared/compat_matrix.json` (docs/ANY-TO-ANY.md section 8), for every kind of device. */
class CompatMatrixTest {
    private val matrix = JSONObject(CompatMatrixTest::class.java.getResourceAsStream("/shared/compat_matrix.json")!!.bufferedReader().readText())
    private val features = matrix.getJSONObject("features")

    private fun kind(name: String) = PeerKind.of(DeviceType.valueOf(name.uppercase()))

    @Test
    fun everyFeatureAndPairMatchesTheFixture() {
        var cells = 0
        for (key in features.keys()) {
            val row = features.getJSONObject(key)
            for (pair in row.keys()) {
                val (actor, target) = pair.split("->")
                cells++
                val want = row.getString(pair) == "enabled"
                assertEquals("$key $pair", want, Compat.supported(kind(actor), kind(target), key))
                // Notes is phone-owned and has no neutral grant: only the pair table applies to it.
                if (key !in Neutral.KEYS) continue
                val got = Compat.effective(kind(actor), kind(target), Negotiation.OK, key, PermissionReport.of(mapOf(key to Grant.ON)))
                assertEquals("$key $pair effective", if (want) Effective.Enabled else Effective.Disabled(Neutral.NOT_SUPPORTED), got)
            }
        }
        assertEquals(14 * 4, cells)  // counted before the skip below
    }

    @Test
    fun aTabletBehavesAsAPhoneAndALaptopAsADesktop() {
        assertEquals(PeerKind.PHONE, PeerKind.of(DeviceType.TABLET))
        assertEquals(PeerKind.DESKTOP, PeerKind.of(DeviceType.LAPTOP))
        for (key in features.keys()) for (other in PeerKind.values()) {
            assertEquals(key, Compat.supported(PeerKind.PHONE, other, key), Compat.supported(kind("tablet"), other, key))
        }
    }

    @Test
    fun everyKeyOfTheFixtureIsAKnownNeutralKeyExceptNotes() {
        assertEquals(setOf("notes"), features.keys().asSequence().toSet() - Neutral.KEYS.toSet())
    }
}
