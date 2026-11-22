/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.SyncDigest
import org.desklink.mobile.webrtc.WebRtcFeatureProfile
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** Notes meta v1 (docs/protocol/notes-meta-v1.md): the shared fixtures, the merge, the wire, storage and the old-peer format. */
@RunWith(RobolectricTestRunner::class)
class NotesMetaTest {
    private fun fixture(name: String) = JSONObject(javaClass.getResourceAsStream("/shared/$name.json")!!.bufferedReader().readText())
    private fun cases(f: JSONObject, key: String) = f.getJSONArray(key).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
    private fun meta(o: Any?) = NoteMeta.parse(o)!!
    private val fx by lazy { fixture("notes_meta") }

    // ---- fixtures -------------------------------------------------------------------------------------------

    @Test
    fun canonicalJsonAndMhMatchTheFixture() {
        for (c in cases(fx, "canonical")) {
            val m = meta(c.getJSONObject("meta"))
            assertEquals(c.getString("name"), c.getString("canonical"), m.canonical())
            if (!m.isEmpty) assertEquals(c.getString("name"), c.getString("mh"), m.mh()) else assertNull("empty meta sends no mh", m.mh())
        }
        val full = fx.getJSONObject("fullMeta")
        assertEquals(full.getString("canonical"), meta(full.getJSONObject("meta")).canonical())
        assertEquals(full.getString("mh"), meta(full.getJSONObject("meta")).mh())
    }

    @Test
    fun parseKeepsWhatIsValidAndIgnoresTheRest() {
        for (c in cases(fx, "parse")) {
            val parsed = NoteMeta.parse(c.getJSONObject("in"))
            assertEquals(c.getString("name"), if (c.isNull("canonical")) null else c.getString("canonical"), parsed?.canonical())
        }
    }

    @Test
    fun mergeIsCommutativeIdempotentAndMatchesTheFixture() {
        for (c in cases(fx, "merge")) {
            val a = meta(c.getJSONObject("a"))
            val b = meta(c.getJSONObject("b"))
            val want = meta(c.getJSONObject("merged"))
            val name = c.getString("name")
            assertEquals(name, want.canonical(), NoteMeta.merge(a, b).canonical())
            assertEquals("$name (swapped)", want.canonical(), NoteMeta.merge(b, a).canonical())
            assertEquals("$name (idempotent)", want, NoteMeta.merge(want, a))
            assertEquals("$name (idempotent 2)", want, NoteMeta.merge(NoteMeta.merge(a, b), b))
        }
    }

    @Test
    fun aFieldTsIsNeverEarlierThanItsLastPlusOne() {
        for (c in cases(fx.getJSONObject("tsRule"), "cases")) {
            val before = if (c.isNull("previous")) NoteMeta.EMPTY else meta(JSONObject().put("v", 1).put("f", JSONObject().put("archived", JSONArray().put(false).put(c.getLong("previous")))))
            assertEquals(c.getLong("ts"), before.with("archived", true, c.getLong("now"))!!.f.getValue("archived").second)
        }
    }

    @Test
    fun noteCasesMatchTheFixture() {
        for (c in cases(fx, "notes")) {
            val name = c.getString("name")
            val shelf = Shelf()
            if (!c.isNull("local")) Shelf.noteFrom(c.getJSONObject("local"))!!.let { shelf.notes[it.id] = it }
            val incoming = Shelf.noteFrom(c.getJSONObject("incoming"))!!
            val outcome = shelf.mergeNote(incoming)
            assertEquals(name, c.getString("outcome").uppercase().let { if (it == "KEPTOURS") "KEPT_OURS" else it }, outcome.name)
            val held = shelf.notes.getValue("n")
            if (c.has("body")) assertEquals(name, c.getString("body"), held.body)
            if (c.has("deleted")) assertEquals(name, c.getBoolean("deleted"), held.deleted)
            assertEquals(name, if (c.isNull("meta")) null else c.getString("meta"), held.meta.takeIf { !it.isEmpty }?.canonical())
            if (c.has("extra")) assertEquals(name, c.getJSONObject("extra").toString(), JSONObject(held.extra.mapValues { Jv.toJ(it.value) }).toString())
            if (c.has("copyMeta")) {
                val copy = shelf.notes.values.single { Shelf.copyBase(it.id) == "n" }
                assertEquals(name, c.getString("copyMeta"), copy.meta.canonical())
            }
        }
    }

    @Test
    fun wantedFollowsTheMhRuleOnlyTowardCapablePeers() {
        for (c in cases(fx, "wanted")) {
            val shelf = Shelf()
            c.optJSONObject("ours")?.let { o ->
                val m = if (o.has("mh")) meta(JSONObject().put("v", 1).put("f", JSONObject().put("archived", JSONArray().put(true).put(5)))) else NoteMeta.EMPTY
                if (o.has("mh")) assertEquals(o.getString("mh"), m.mh())
                shelf.notes["n"] = Note("n", created = 1, modified = o.getLong("modified"), meta = m)
            }
            val got = shelf.wanted(ShelfKind.NOTES, JSONArray().put(c.getJSONObject("entry")), c.getBoolean("capable"))
            assertEquals(c.getString("name"), c.getBoolean("fetch"), got == listOf("n"))
        }
    }

    @Test
    fun revIncludesMhOnlyWhenListed() {
        for (c in cases(fx, "rev")) {
            val entries = c.getJSONArray("entries")
            val packet = NetworkPacket("desklink.notes").apply { this["op"] = "index"; this["items"] = entries }
            val parts = c.getJSONArray("parts").let { a -> (0 until a.length()).map { a.getString(it) } }
            assertEquals(c.getString("name"), c.getString("rev"), NotesPlugin.indexRev(listOf(packet)))
            assertEquals(c.getString("rev"), SyncDigest.rev(parts.sorted()))
        }
    }

    @Test
    fun attachmentManifestAndOpsFollowTheFixture() {
        val att = fixture("notes_att")
        for (c in cases(att, "manifest")) {
            val got = NoteMeta.validAtt(c.getString("hash"), Jv.normOrNull(c.getJSONObject("entry")))
            assertEquals(c.getString("name"), c.getBoolean("valid"), got != null)
        }
        for (c in cases(att, "ops")) {
            val p = c.getJSONObject("packet")
            val ok = when (p.getString("op")) {
                "attneed", "attack" -> NotesAtt.hashes(p) != null
                "attnone" -> NotesAtt.none(p) != null
                else -> false
            }
            assertEquals(c.getString("name"), c.getBoolean("valid"), ok)
        }
    }

    @Test
    fun attachmentLimitsHoldAtTheirBoundaries() {
        val att = fixture("notes_att")
        val l = att.getJSONObject("limits")
        assertEquals(l.getLong("PHOTO_PICK_MAX_BYTES"), AttLimits.PHOTO_PICK_MAX_BYTES)
        assertEquals(l.getInt("PHOTO_MAX_EDGE_PX"), AttLimits.PHOTO_MAX_EDGE_PX)
        assertEquals(l.getLong("IMAGE_MAX_BYTES"), AttLimits.IMAGE_MAX_BYTES)
        assertEquals(l.getLong("VIDEO_MAX_BYTES"), AttLimits.VIDEO_MAX_BYTES)
        assertEquals(l.getLong("DRAWING_MAX_BYTES"), AttLimits.DRAWING_MAX_BYTES)
        assertEquals(l.getLong("AUDIO_MAX_BYTES"), AttLimits.AUDIO_MAX_BYTES)
        assertEquals(l.getLong("AUDIO_MAX_MS"), AttLimits.AUDIO_MAX_MS)
        assertEquals(l.getLong("FILE_MAX_BYTES"), AttLimits.FILE_MAX_BYTES)
        assertEquals(l.getInt("NOTE_MAX_ATTACHMENTS"), AttLimits.NOTE_MAX_ATTACHMENTS)
        assertEquals(l.getLong("NOTE_MAX_BYTES"), AttLimits.NOTE_MAX_BYTES)
        assertEquals(l.getLong("STORE_CAP_BYTES"), AttLimits.STORE_CAP_BYTES)
        assertEquals(l.getInt("concurrent"), AttLimits.CONCURRENT_TRANSFERS)
        assertEquals(cases(l, "kind").map { it.getString("kind") }, cases(l, "kind").map { AttLimits.kind(it.getString("m")).name.lowercase() })
        assertEquals(l.getJSONArray("transferOrder").let { a -> (0 until a.length()).map { a.getString(it) } }, AttLimits.TRANSFER_ORDER.map { it.name.lowercase() })
        for (c in cases(att, "boundary")) {
            val e = JSONObject().put("n", "a").put("m", c.getString("m")).put("s", c.getLong("s")).apply { if (c.has("d")) put("d", c.getLong("d")) }
            assertEquals(c.getString("name"), c.getBoolean("valid"), NoteMeta.validAtt("0".repeat(64), Jv.normOrNull(e)) != null)
        }
        for (c in cases(att, "perNote")) {
            val sizes = c.getJSONArray("sizes").let { a -> (0 until a.length()).map { a.getLong(it) } }
            assertEquals(c.getString("name"), c.getBoolean("valid"), AttLimits.noteFits(sizes))
        }
        for (c in cases(att, "store")) assertEquals(c.getString("name"), c.getString("verdict"), AttLimits.storeVerdict(c.getLong("used"), c.getLong("add")))
    }

    // ---- the old format is untouched ----------------------------------------------------------------------------

    private fun fullMeta() = meta(fx.getJSONObject("fullMeta").getJSONObject("meta"))

    @Test
    fun towardAPeerWithoutTheCapabilityTheFormatIsExactlyToday() {
        val plain = Note("a", "T", "body", true, 1, 5, 3, ancestors = listOf(3, 2))
        val rich = plain.copy(meta = fullMeta(), extra = mapOf("future" to 1L))
        val a = Shelf().apply { notes["a"] = plain }
        val b = Shelf().apply { notes["a"] = rich }
        assertEquals(a.indexPackets(ShelfKind.NOTES).single().getJSONArray("items").toString(), b.indexPackets(ShelfKind.NOTES).single().getJSONArray("items").toString())
        assertEquals(a.itemValues(ShelfKind.NOTES, listOf("a")).toString(), b.itemValues(ShelfKind.NOTES, listOf("a")).toString())
        assertEquals(NotesPlugin.indexRev(a.indexPackets(ShelfKind.NOTES)), NotesPlugin.indexRev(b.indexPackets(ShelfKind.NOTES)))
        val item = b.itemValues(ShelfKind.NOTES, listOf("a"), meta = true).single()
        assertTrue(item.has("meta") && item.has("future"))
        assertTrue(b.indexPackets(ShelfKind.NOTES, meta = true).single().getJSONArray("items").getJSONObject(0).has("mh"))
        // And a fetch from an old peer is answered in the old format whatever we hold.
        val reply = b.handle(ShelfKind.NOTES, NetworkPacket("desklink.notes").apply { this["op"] = "fetch"; this["ids"] = listOf("a") }, "old", meta = false).first.single()
        assertFalse(reply.getJSONArray("items")!!.getJSONObject(0).has("meta"))
    }

    // ---- sync between two shelves --------------------------------------------------------------------------------

    private fun wire(p: NetworkPacket) = NetworkPacket.unserialize(p.serialize())

    /** [packets] from x to y (and all answers) until quiet; both speak meta unless [meta] is off. */
    private fun pump(x: Shelf, y: Shelf, packets: List<NetworkPacket>, meta: Boolean = true) {
        val queue = ArrayDeque(packets.map { true to it })
        var guard = 0
        while (queue.isNotEmpty()) {
            check(guard++ < 500) { "no quiet" }
            val (toY, p) = queue.removeFirst()
            val (answers, _) = if (toY) y.handle(ShelfKind.NOTES, wire(p), "x", meta) else x.handle(ShelfKind.NOTES, wire(p), "y", meta)
            queue.addAll(answers.map { !toY to it })
        }
    }

    private fun connect(x: Shelf, y: Shelf, meta: Boolean = true) {
        pump(x, y, x.indexPackets(ShelfKind.NOTES, meta), meta)
        pump(y, x, y.indexPackets(ShelfKind.NOTES, meta), meta)
    }

    private fun both(shelf: Note) = Shelf().apply { notes[shelf.id] = shelf; synced[shelf.id] = shelf.modified } to Shelf().apply { notes[shelf.id] = shelf; synced[shelf.id] = shelf.modified }

    private val base = Note("n", body = "hello", created = 1, modified = 100)
    private fun setMeta(s: Shelf, field: String, value: Any, now: Long) = assertTrue(s.applyMeta("n", field, value, now))

    @Test
    fun concurrentMetaFieldsConvergeInTwoRoundsWithEqualMh() {
        val (a, b) = both(base)
        setMeta(a, "archived", true, 1000)
        setMeta(b, "icon", "📌", 1001)
        setMeta(b, "archived", false, 1002)
        connect(a, b)
        assertEquals(a.notes["n"]!!.meta.mh(), b.notes["n"]!!.meta.mh())
        assertEquals(false, a.notes["n"]!!.meta.f.getValue("archived").first)
        assertEquals(100L, a.notes["n"]!!.modified)
        assertEquals("no body change, no copy", 1, a.notes.size)
        assertEquals(1, b.notes.size)
        // Settled: a second connect sends nothing wanted.
        assertTrue(a.wanted(ShelfKind.NOTES, JSONArray(b.indexPackets(ShelfKind.NOTES, true).single().getJSONArray("items").toString()), true).isEmpty())
    }

    @Test
    fun anEditAndATrashOrArchiveBothSurviveAndNeverMakeACopy() {
        val (a, b) = both(base)
        a.applyEdit("n", null, 500) { it.copy(body = "edited") }
        setMeta(b, "trashed", 900L, 900)
        setMeta(b, "archived", true, 901)
        connect(a, b)
        for (s in listOf(a, b)) {
            assertEquals(1, s.notes.size)
            assertEquals("edited", s.notes["n"]!!.body)
            assertEquals(900L, s.notes["n"]!!.meta.f.getValue("trashed").first)
        }
        assertEquals(a.notes["n"]!!.meta, b.notes["n"]!!.meta)
    }

    @Test
    fun equalTsTieTakesTheLargerCanonicalValueOnBothSides() {
        val (a, b) = both(base)
        setMeta(a, "icon", "a", 1000)
        setMeta(b, "icon", "b", 1000)
        connect(a, b)
        assertEquals("b", a.notes["n"]!!.meta.f.getValue("icon").first)
        assertEquals("b", b.notes["n"]!!.meta.f.getValue("icon").first)
    }

    @Test
    fun anOldPeersEditKeepsOurMetaAndUnknownKeys() {
        val (a, _) = both(base.copy(meta = fullMeta(), extra = mapOf("future" to 1L)))
        // An old build never sends meta or unknown keys: its edit names our version as its parent.
        val old = Note("n", body = "old peer edit", created = 1, modified = 200, parent = 100)
        assertEquals(Merged.TAKEN, a.mergeNote(old, "old"))
        val held = a.notes["n"]!!
        assertEquals("old peer edit", held.body)
        assertEquals(fullMeta(), held.meta)
        assertEquals(mapOf("future" to 1L), held.extra)
    }

    @Test
    fun aDeleteDropsMetaAndAMetaEditOnATombstoneIsRefused() {
        val (a, b) = both(base.copy(meta = fullMeta()))
        a.applyEdit("n", null, 500) { it.copy(deleted = true) }
        assertTrue(a.notes["n"]!!.meta.isEmpty)
        assertFalse(a.applyMeta("n", "archived", true, 600))
        setMeta(b, "icon", "x", 700)
        connect(a, b)
        assertTrue(b.notes["n"]!!.deleted)
        assertTrue(b.notes["n"]!!.meta.isEmpty)
        assertNull(a.indexPackets(ShelfKind.NOTES, true).single().getJSONArray("items").getJSONObject(0).optString("mh", null))
    }

    @Test
    fun aMetaEditNeverMovesTheVersionChain() {
        val (a, _) = both(base.copy(ancestors = listOf(50), parent = 50))
        val before = a.notes["n"]!!
        setMeta(a, "locked", true, 5000)
        val after = a.notes["n"]!!
        assertEquals(listOf(before.modified, before.parent, before.ancestors), listOf(after.modified, after.parent, after.ancestors))
        assertFalse("the same value is no edit", a.applyMeta("n", "locked", true, 6000))
        assertFalse(a.applyMeta("n", "icon", "123456789", 6000))
        assertFalse(a.applyMeta("n", "bad field", true, 6000))
        setMeta(a, "locked", false, 1) // an old clock still goes after the last write
        assertEquals(5001L, a.notes["n"]!!.meta.f.getValue("locked").second)
    }

    @Test
    fun aMetaOnlyChangeIsSavedByTheReceiver() {
        val (a, b) = both(base)
        setMeta(a, "archived", true, 1000)
        val (_, changed) = b.handle(ShelfKind.NOTES, NetworkPacket("desklink.notes").apply {
            this["op"] = "items"; this["items"] = JSONArray().put(Shelf.toJson(a.notes["n"]!!, meta = true))
        }, "x", meta = true)
        assertTrue(changed)
    }

    @Test
    fun twoThousandNotesIndexUnderTheBudgetAndRateLimit() {
        val s = Shelf()
        repeat(2000) { s.notes["note-$it-${"x".repeat(20)}"] = Note("note-$it-${"x".repeat(20)}", body = "b", created = 1, modified = 1000L + it, meta = fullMeta()) }
        val packets = s.indexPackets(ShelfKind.NOTES, meta = true)
        packets.forEach { assertTrue(it.serialize().toByteArray().size <= Shelf.PACKET_BUDGET) }
        assertEquals(2000, packets.sumOf { it.getJSONArray("items")!!.length() })
        // The index, 20 fetches of 100 and their replies of ~12 notes a packet stay far below one minute's allowance.
        val replies = (0 until 2000).chunked(100).sumOf { ids -> Shelf.itemsPackets(ShelfKind.NOTES, s.itemValues(ShelfKind.NOTES, ids.map { "note-$it-${"x".repeat(20)}" }, true)).size }
        assertTrue("${packets.size} + 20 fetches + $replies replies", packets.size + 20 + replies < NotesPlugin.MAX_PACKETS_PER_MINUTE)
    }

    @Test
    fun theWorstNoteItemStillFitsOnePacket() {
        val w = fx.getJSONObject("worstCase")
        val unit = w.getString("bodyUnit")
        var n = 0
        while (Shelf.syncable(unit.repeat(n + 1))) n++
        val body = unit.repeat(n)
        // Meta at its cap: 12 attachments and a filler key, then extra at its cap.
        var m = NoteMeta.EMPTY
        for (i in 1..w.getInt("maxAttachments")) m = m.withAttachment("%064x".format(i), mapOf("n" to "attachment-$i.jpg", "s" to 123456L, "m" to "image/jpeg", "w" to "A".repeat(8)))!!
        val fields = fullMeta().f
        m = m.copy(f = fields)
        var fill = 0
        while (true) {
            val next = m.copy(x = mapOf("k" to "é".repeat(fill + 1)))
            if (Jv.bytes(next.canonical()) > w.getInt("maxMetaBytes")) break
            fill++
        }
        m = m.copy(x = mapOf("k" to "é".repeat(fill)))
        assertTrue(Jv.bytes(m.canonical()) > w.getInt("maxMetaBytes") - 4)
        val extra = JSONObject().put("zz", "x".repeat(200)).let { NoteExtra.parse(it) }
        val note = Note("0123456789".repeat(3) + "ab", "📌".repeat(Shelf.MAX_NOTE_TITLE_CHARS), body, true, 1, 1700000000000, 1699999999999, ancestors = List(8) { 1700000000000 - it }, meta = m, extra = extra)
        val item = Shelf.toJson(note, meta = true)
        val size = item.toString().toByteArray().size
        assertTrue("$size > ${w.getInt("itemBudget")}", size <= w.getInt("itemBudget"))
        assertEquals(w.getInt("itemBudget"), Shelf.PACKET_BUDGET - 256)
        assertEquals(1, Shelf.itemsPackets(ShelfKind.NOTES, listOf(item)).size)
    }

    // ---- storage ---------------------------------------------------------------------------------------------

    @Test
    fun storedVersionTwoCarriesMetaAndReadsVersionOne() {
        val s = Shelf().apply { notes["n"] = base.copy(meta = fullMeta(), extra = mapOf("future" to 1L)) }
        val stored = s.toStored()
        assertEquals(2, stored.getInt("version"))
        assertEquals(s.notes, Shelf.fromStored(JSONObject(stored.toString())).notes)
        val v1 = JSONObject(stored.toString()).put("version", 1).put("notes", JSONArray().put(Shelf.toJson(base)))
        assertEquals(base, Shelf.fromStored(v1).notes["n"])
        assertEquals(2, Shelf.STORED_VERSION)
        val v3 = JSONObject(stored.toString()).put("version", 3)
        assertTrue(runCatching { Shelf.fromStored(v3) }.isFailure)
    }

    @Test
    fun theV1BackupIsWrittenOnceAndNeverOverwritten() {
        val dir = File(System.getProperty("java.io.tmpdir"), "notes-bak-${System.nanoTime()}").apply { mkdirs() }
        try {
            val base = File(dir, "shelf.sealed")
            NotesStore.backupV1(base, byteArrayOf(1, 2, 3))
            val bak = File(dir, NotesStore.BACKUP_V1)
            assertEquals("shelf.v1.bak.sealed", bak.name)
            assertEquals(listOf<Byte>(1, 2, 3), bak.readBytes().toList())
            NotesStore.backupV1(base, byteArrayOf(9, 9))
            assertEquals(listOf<Byte>(1, 2, 3), bak.readBytes().toList())
            assertFalse(File(bak.path + ".tmp").exists())
        } finally {
            dir.deleteRecursively()
        }
    }

    // ---- capabilities ------------------------------------------------------------------------------------------

    @Test
    fun capabilityConstantsAreMirroredAndOnlyMetaIsAdvertised() {
        assertEquals("desklink.notes.meta.v1", DeskLinkProtocol.PACKET_TYPE_NOTES_META_V1)
        assertEquals("desklink.notes.att.v1", DeskLinkProtocol.PACKET_TYPE_NOTES_ATT_V1)
        assertTrue(WebRtcFeatureProfile.allows(DeskLinkProtocol.PACKET_TYPE_NOTES_META_V1))
        assertFalse("attachments are declared, not advertised, in Phase 0", WebRtcFeatureProfile.allows(DeskLinkProtocol.PACKET_TYPE_NOTES_ATT_V1))
        assertFalse(NotesPlugin.peerHasMeta("nobody"))
        WebRtcFeatureProfile.recordPeer("p1", listOf("desklink.notes", "desklink.notes.meta.v1"), listOf("desklink.notes", "desklink.notes.meta.v1"))
        WebRtcFeatureProfile.recordPeer("p2", listOf("desklink.notes", "desklink.notes.meta.v1"), listOf("desklink.notes"))
        assertTrue(NotesPlugin.peerHasMeta("p1"))
        assertFalse("both ways", NotesPlugin.peerHasMeta("p2"))
        WebRtcFeatureProfile.forgetPeer("p1")
        WebRtcFeatureProfile.forgetPeer("p2")
        assertNotNull(DeskLinkProtocol.PACKET_TYPE_NOTES_ATT_V1)
    }
}
