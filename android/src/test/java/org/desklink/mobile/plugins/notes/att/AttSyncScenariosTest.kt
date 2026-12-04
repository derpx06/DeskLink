/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.plugins.notes.NotesPlugin
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.desklink.mobile.webrtc.WebRtcFeatureProfile
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.ByteArrayInputStream
import java.io.File
import java.security.MessageDigest
import java.util.Random
import javax.crypto.spec.SecretKeySpec

/** Two phones' attachment sessions exchanging the real `desklink.notes` ops, with the file transfer faked as the file engine delivers it. */
@RunWith(RobolectricTestRunner::class)
class AttSyncScenariosTest {
    private lateinit var root: File
    private val log = mutableListOf<String>()
    private var clock = 1_000L

    private inner class Peer(val name: String) {
        val dir = File(root, name).also { it.mkdirs() }
        val store = AttBlobStore(dir) { SecretKeySpec(ByteArray(32) { 7 }, "AES") }
        val wants = mutableListOf<AttWant>()
        val progress = HashMap<String, AttProgress?>()
        lateinit var peer: Peer
        lateinit var sync: AttSync
        /** Mutates the bytes in flight (a damaged copy). */
        var tamper: ((ByteArray) -> ByteArray)? = null
        /** Ends the next transfer without delivering (the link was cut). */
        var cutNext = false
        val sent = mutableListOf<String>()

        fun connect(other: Peer) {
            peer = other
            sync = AttSync(
                store = { store }, wants = { wants.toList() },
                out = { p -> log += "$name:${p.getStringOrNull("op")}"; peer.sync.onPacket(NetworkPacket.unserialize(p.serialize())) },
                startSend = { h, size -> transfer(h, size) }, now = { clock },
                status = { h, p -> progress[h] = p },
            )
        }

        private fun transfer(hash: String, size: Long) {
            sent += hash
            val plain = store.open(hash).use { it.readBytes() }
            val bytes = tamper?.invoke(plain) ?: plain
            val delivered = when {
                cutNext -> { cutNext = false; false }
                !peer.sync.accepts(hash, size) -> false
                else -> {
                    val f = File(peer.dir, "partial-$hash").also { it.writeBytes(bytes) }
                    peer.sync.received(hash, f)
                    true
                }
            }
            if (!delivered) peer.sync.receiveEnded(hash)
            sync.sendEnded(hash)
        }

        fun add(b: ByteArray, mime: String = "image/jpeg"): String {
            val h = store.put(ByteArrayInputStream(b), 100L shl 20)
            wants += AttWant(h, b.size.toLong(), mime)
            return h
        }
    }

    private fun pair(): Pair<Peer, Peer> {
        val a = Peer("a"); val b = Peer("b")
        a.connect(b); b.connect(a)
        return a to b
    }

    @Before fun setUp() { root = File.createTempFile("attsync", "d").also { it.delete(); it.mkdirs() } }
    @After fun tearDown() { root.deleteRecursively() }

    private fun bytes(n: Int, seed: Long) = ByteArray(n).also { Random(seed).nextBytes(it) }
    private fun sha(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }

    @Test fun anAttachmentAddedOnTheOnePhoneArrivesOnTheOther() {
        val (a, b) = pair()
        val data = bytes(3_000_000, 1)
        val h = a.add(data)
        b.wants += AttWant(h, data.size.toLong(), "image/jpeg") // the note landed with its manifest
        b.sync.scan()
        assertEquals(sha(data), h)
        assertTrue(b.store.has(h))
        assertEquals(data.toList(), b.store.open(h).use { it.readBytes() }.toList())
        assertEquals(listOf("b:attneed", "b:attack"), log)
        assertNull("progress cleared", b.progress[h])
        assertTrue(b.dir.listFiles()!!.none { it.name.startsWith("partial") })
    }

    @Test fun aCopyThatHashesToSomethingElseIsRejectedThreeTimesThenParked() {
        val (a, b) = pair()
        val data = bytes(5000, 2)
        val h = a.add(data)
        b.wants += AttWant(h, 5000, "image/jpeg")
        a.tamper = { it.copyOf().also { x -> x[0] = (x[0] + 1).toByte() } }
        b.sync.scan()
        assertFalse(b.store.has(h))
        assertEquals("three tries and no more", 3, a.sent.size)
        assertEquals(setOf(h), b.sync.failed())
        assertEquals(AttProgress.State.FAILED, b.progress[h]!!.state)
        // Retry with an honest copy.
        a.tamper = null
        b.sync.retry()
        assertTrue(b.store.has(h))
        assertTrue(b.sync.failed().isEmpty())
    }

    @Test fun aCopyOfTheWrongSizeIsRejected() {
        val (a, b) = pair()
        val data = bytes(4000, 3)
        val h = a.add(data)
        b.wants += AttWant(h, 4001, "image/jpeg") // the manifest says another size
        b.sync.scan()
        assertTrue("an offer of another size is not accepted", a.sent.isNotEmpty())
        assertFalse(b.store.has(h))
    }

    @Test fun aCutTransferIsAskedForAgainAndTheFileEngineResumes() {
        val (a, b) = pair()
        val data = bytes(2000, 4)
        val h = a.add(data)
        b.wants += AttWant(h, 2000, "image/jpeg")
        a.cutNext = true
        b.sync.scan()
        assertFalse(b.store.has(h))
        assertTrue("not a bad copy: nothing parked", b.sync.failed().isEmpty())
        b.sync.scan() // the next scan (after the link returned) asks again
        assertTrue(b.store.has(h))
        assertEquals(2, a.sent.size)
    }

    @Test fun imagesComeFirstThenAudioFilesVideoAndSmallerFirst() {
        val (a, b) = pair()
        val items = listOf("video/mp4" to 500, "application/pdf" to 100, "audio/mp4" to 300, "image/png" to 900, "image/jpeg" to 200)
        items.forEachIndexed { i, (m, n) -> val h = a.add(bytes(n, 10L + i), m); b.wants += AttWant(h, n.toLong(), m) }
        b.sync.scan()
        val order = a.sent.map { h -> b.wants.first { it.hash == h }.mime }
        assertEquals(listOf("image/jpeg", "image/png", "audio/mp4", "application/pdf", "video/mp4"), order)
    }

    @Test fun theHolderSendsTwoAtATime() {
        val a = Peer("a"); val b = Peer("b")
        val started = mutableListOf<String>()
        a.connect(b); b.connect(a)
        // A holder whose transfers stay open until it is told.
        a.sync = AttSync({ a.store }, { a.wants }, { b.sync.onPacket(NetworkPacket.unserialize(it.serialize())) }, { h, _ -> started += h }, { clock }, { _, _ -> })
        val hs = (1..5).map { a.add(bytes(100, it.toLong())) }
        a.sync.onPacket(NotesAttOps.need(hs))
        assertEquals(AttLimits.CONCURRENT_TRANSFERS, started.size)
        a.sync.sendEnded(started[0])
        assertEquals(3, started.size)
    }

    @Test fun aHolderWithoutTheBlobSaysGoneAndIsNotAskedAgainUntilItsNoteChanges() {
        val (a, b) = pair()
        val h = "c".repeat(64)
        b.wants += AttWant(h, 10, "image/jpeg")
        b.sync.scan()
        assertTrue(log.contains("a:attnone"))
        log.clear()
        b.sync.scan()
        assertEquals("not asked again", emptyList<String>(), log)
        b.sync.peerNoteChanged()
        b.sync.scan()
        assertEquals(listOf("b:attneed", "a:attnone"), log)
    }

    @Test fun fullBacksOffSixtySecondsAndTooLargeIsNeverAskedAgain() {
        val (_, b) = pair()
        val h = "d".repeat(64)
        val out = mutableListOf<String>()
        val s = AttSync({ b.store }, { listOf(AttWant(h, 10, "image/jpeg")) }, { out += it.getStringOrNull("op")!! }, { _, _ -> }, { clock }, { _, _ -> })
        s.scan(); s.onPacket(NotesAttOps.none(h, "full"))
        out.clear()
        s.scan(); assertEquals(emptyList<String>(), out)
        clock += 59_999
        s.scan(); assertEquals(emptyList<String>(), out)
        clock += 1
        s.scan(); assertEquals(listOf("attneed"), out)
        s.onPacket(NotesAttOps.none(h, "toolarge"))
        out.clear(); clock += 10_000_000
        s.scan(); assertEquals(emptyList<String>(), out)
        assertEquals(setOf(h), s.failed())
    }

    @Test fun anOverQuotaBlobIsNotAskedFor() {
        val (_, b) = pair()
        b.wants += AttWant("e".repeat(64), AttLimits.STORE_CAP_BYTES + 1, "application/pdf")
        b.sync.scan()
        assertEquals(emptyList<String>(), log)
        assertEquals(AttProgress.State.FAILED, b.progress["e".repeat(64)]!!.state)
        assertFalse(b.sync.accepts("e".repeat(64), AttLimits.STORE_CAP_BYTES + 1))
    }

    @Test fun anUnrequestedOrAlreadyHeldOfferIsRefused() {
        val (a, b) = pair()
        val data = bytes(100, 9)
        val h = a.add(data)
        assertFalse("nothing was asked", b.sync.accepts(h, 100))
        b.wants += AttWant(h, 100, "image/jpeg")
        b.sync.scan()
        assertFalse("held now", b.sync.accepts(h, 100))
    }

    @Test fun malformedOpsAreIgnored() {
        val (_, b) = pair()
        b.sync.onPacket(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_NOTES).apply { this["op"] = "attnone"; this["h"] = "xyz"; this["reason"] = "gone" })
        b.sync.onPacket(NetworkPacket(DeskLinkProtocol.PACKET_TYPE_NOTES).apply { this["op"] = "attneed" })
        assertEquals(emptyList<String>(), log)
    }

    @Test fun noAttPacketsGoToAPeerWithoutTheCapability() {
        WebRtcFeatureProfile.recordPeer("old", listOf("desklink.notes"), listOf("desklink.notes"))
        WebRtcFeatureProfile.recordPeer("meta", listOf("desklink.notes", "desklink.notes.meta.v1"), listOf("desklink.notes", "desklink.notes.meta.v1"))
        val both = listOf("desklink.notes", "desklink.notes.meta.v1", "desklink.notes.att.v1")
        WebRtcFeatureProfile.recordPeer("new", both, both)
        WebRtcFeatureProfile.recordPeer("half", both, listOf("desklink.notes", "desklink.notes.meta.v1"))
        assertFalse(NotesPlugin.peerHasAtt("unknown"))
        assertFalse(NotesPlugin.peerHasAtt("old"))
        assertFalse("meta alone is not att", NotesPlugin.peerHasAtt("meta"))
        assertFalse("both ways", NotesPlugin.peerHasAtt("half"))
        assertTrue(NotesPlugin.peerHasAtt("new"))
        assertNull("no session without the capability", AttHub.session("old"))
        listOf("old", "meta", "new", "half").forEach(WebRtcFeatureProfile::forgetPeer)
    }

    @Test fun theOfferFieldsFollowTheFixture() {
        val o = org.json.JSONObject(javaClass.getResource("/shared/notes_att.json")!!.readText()).getJSONObject("offer")
        assertEquals(AttHub.FOLDER, o.getString("folder"))
        assertEquals(0, o.getInt("mtime"))
    }
}
