/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.plugins.notes.Note
import org.desklink.mobile.plugins.notes.NoteMeta
import org.desklink.mobile.plugins.notes.editor.BlockParser
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Random

class AttRefTest {
    private val h = "ab".repeat(32)
    private fun fixture(): JSONObject = JSONObject(javaClass.getResource("/shared/notes_att.json")!!.readText())

    @Test fun theFixtureLinesParseAndWriteBackExactly() {
        val refs = fixture().getJSONArray("refs")
        for (i in 0 until refs.length()) {
            val c = refs.getJSONObject(i)
            val line = c.getString("line")
            val ref = AttRef.parse(line)
            if (c.isNull("parse")) { assertNull(c.getString("name"), ref); continue }
            val want = c.getJSONObject("parse")
            assertEquals(c.getString("name"), want.getBoolean("image"), ref!!.image)
            assertEquals(want.getString("name"), ref.name)
            assertEquals(want.getString("hash"), ref.hash)
            assertEquals("lossless", line, ref.line())
        }
    }

    @Test fun anyNameSurvivesEscaping() {
        val r = Random(5)
        repeat(300) {
            val name = String(CharArray(r.nextInt(12)) { "ab \\[]()!x".random(kotlin.random.Random(r.nextLong())) })
            val ref = AttRef(it % 2 == 0, name, h)
            assertEquals(ref, AttRef.parse(ref.line()))
        }
    }

    @Test fun aReferenceLineSurvivesTheBlockParserUntouched() {
        val body = "intro\n![photo](desklink-attachment:$h)\n[a\\[1\\].pdf](desklink-attachment:$h)\nbad ![x](desklink-attachment:${h.uppercase()})\ntail"
        assertEquals(body, BlockParser.serialise(BlockParser.parse(body)))
        assertEquals(2, AttRef.all(body).size)
    }

    @Test fun tombstonesFollowTheFixture() {
        val t = fixture().getJSONObject("tombstone")
        assertEquals("rm_", t.getString("fieldPrefix"))
        assertEquals(29, t.getInt("hashChars"))
        val cases = t.getJSONArray("cases")
        for (i in 0 until cases.length()) {
            val c = cases.getJSONObject(i)
            val f = c.getJSONObject("f")
            val name = f.keys().asSequence().firstOrNull() ?: AttManifest.tombField(c.getString("hash"))
            assertEquals(AttManifest.tombField(c.getString("hash")), name)
            var meta = NoteMeta.EMPTY.withAttachment(c.getString("hash"), mapOf("n" to "a", "s" to 1L, "m" to "x/y"))!!
            f.keys().forEach { k -> val p = f.getJSONArray(k); meta = meta.copy(f = meta.f + (k to (p.getLong(0) to p.getLong(1)))) }
            assertEquals(c.getString("name"), c.getBoolean("live"), AttManifest.isLive(meta, c.getString("hash")))
        }
    }

    private fun entry(s: Long, m: String = "image/jpeg") = mapOf<String, Any?>("n" to "a", "s" to s, "m" to m)

    @Test fun removeAndReAddWithinTheLimits() {
        var m = AttManifest.add(NoteMeta.EMPTY, h, entry(5), 10)!!
        assertTrue(AttManifest.isLive(m, h))
        m = AttManifest.remove(m, h, 20)!!
        assertFalse(AttManifest.isLive(m, h))
        assertTrue("the entry stays on the wire", h in m.att)
        assertEquals(0, AttManifest.live(m).size)
        assertNull("not live: nothing to remove", AttManifest.remove(m, h, 30))
        m = AttManifest.add(m, h, entry(5), 40)!!
        assertTrue(AttManifest.isLive(m, h))
    }

    @Test fun aNoteHoldsTwentyLiveAttachmentsAndThreeHundredMiB() {
        var m = NoteMeta.EMPTY
        for (i in 0 until 20) m = AttManifest.add(m, "%064x".format(i + 1), mapOf("n" to "f$i", "s" to 1L, "m" to "x/y"), 1L)!!
        assertNull("21st", AttManifest.add(m, "%064x".format(99), entry(1), 1))
        // 300 MiB combined
        var big = NoteMeta.EMPTY
        for (i in 0 until 6) big = AttManifest.add(big, "%064x".format(i + 1), mapOf("n" to "b", "s" to (50L shl 20), "m" to "application/pdf"), 1L)!!
        assertNotNull(AttManifest.liveSizes(big))
        assertNull("301 MiB", AttManifest.add(big, "%064x".format(50), entry(1), 1))
        assertEquals("full", AttManifest.refusal(big, "%064x".format(50), entry(1)))
    }

    @Test fun gcKeepsReferencedAndDeletesAfterTheGrace() {
        val note = Note("n", body = "", created = 1, modified = 1, meta = AttManifest.add(NoteMeta.EMPTY, h, entry(5), 1)!!)
        val ref = AttGc.referenced(listOf(note))
        assertEquals(setOf(h), ref)
        assertEquals(emptySet<String>(), AttGc.referenced(listOf(note.copy(deleted = true, meta = NoteMeta.EMPTY))))
        val day = 24L * 3600 * 1000
        val p1 = AttGc.plan(emptySet(), listOf(h), emptyMap(), emptySet(), 1000)
        assertEquals(emptyList<String>(), p1.delete); assertEquals(mapOf(h to 1000L), p1.orphanedAt)
        assertEquals("6 days", emptyList<String>(), AttGc.plan(emptySet(), listOf(h), p1.orphanedAt, emptySet(), 1000 + 7 * day - 1).delete)
        assertEquals("7 days", listOf(h), AttGc.plan(emptySet(), listOf(h), p1.orphanedAt, emptySet(), 1000 + 7 * day).delete)
        assertEquals("busy", emptyList<String>(), AttGc.plan(emptySet(), listOf(h), p1.orphanedAt, setOf(h), 1000 + 8 * day).delete)
        assertEquals("a reference clears the record", emptyMap<String, Long>(), AttGc.plan(setOf(h), listOf(h), p1.orphanedAt, emptySet(), 5).orphanedAt)
        assertEquals("on demand", listOf(h), AttGc.plan(emptySet(), listOf(h), emptyMap(), emptySet(), 5, immediate = true).delete)
        assertEquals(7 * day, AttGc.GRACE_MS)
        assertEquals(fixture().getJSONObject("blob").getLong("gcGraceMs"), AttGc.GRACE_MS)
        assertEquals(AttLimits.CONCURRENT_TRANSFERS, fixture().getJSONObject("limits").getInt("concurrent"))
    }

    @Test fun linesGoAtTheEndOrWhereTheReplacedAttachmentWas() {
        val old = AttRef(true, "a", "a".repeat(64)).line()
        val new = AttRef(false, "b", "b".repeat(64)).line()
        assertEquals(new, AttRef.placed("", listOf(new)))
        assertEquals("x\n$new", AttRef.placed("x", listOf(new)))
        assertEquals("x\n$new\ny", AttRef.placed("x\n$old\ny", listOf(new), "a".repeat(64)))
        assertEquals("x\n$new", AttRef.placed("x", listOf(new), "a".repeat(64)))
    }
}
