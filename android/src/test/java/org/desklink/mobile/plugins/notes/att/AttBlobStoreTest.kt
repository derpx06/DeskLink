/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.File
import java.io.RandomAccessFile
import java.security.MessageDigest
import java.util.Random
import javax.crypto.spec.SecretKeySpec

class AttBlobStoreTest {
    private lateinit var dir: File
    private lateinit var store: AttBlobStore

    @Before fun setUp() {
        dir = File.createTempFile("att", "dir").also { it.delete(); it.mkdirs() }
        store = AttBlobStore(dir) { SecretKeySpec(ByteArray(32) { it.toByte() }, "AES") }
    }

    @After fun tearDown() { dir.deleteRecursively() }

    private fun bytes(n: Int, seed: Long = 1) = ByteArray(n).also { Random(seed).nextBytes(it) }
    private fun sha(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }
    private fun put(b: ByteArray, max: Long = 100L shl 20) = store.put(ByteArrayInputStream(b), max)
    private fun read(h: String) = store.open(h).use { it.readBytes() }

    @Test fun aBlobPutAgainCountsAsJustWritten() {
        val b = bytes(50)
        val h = put(b)
        File(dir, "$h.blob").setLastModified(System.currentTimeMillis() - 3_600_000)
        assertFalse(store.touchedWithin(h, AttGc.FRESH_MS))
        put(b) // the same picture attached again, its note not saved yet
        assertTrue(store.touchedWithin(h, AttGc.FRESH_MS))
    }

    @Test fun roundTripsAtChunkBoundaries() {
        val c = AttBlobStore.CHUNK
        for (n in listOf(0, 1, 100, c - 1, c, c + 1, 2 * c, 2 * c + 7)) {
            val b = bytes(n, n.toLong())
            val h = put(b)
            assertEquals(sha(b), h)
            assertEquals("size $n", n.toLong(), store.size(h))
            assertArrayEquals("content $n", b, read(h))
            assertTrue(store.verify(h))
        }
    }

    @Test fun nothingOnDiskIsPlaintext() {
        val b = ByteArray(5000) { 'A'.code.toByte() }
        val h = put(b)
        val raw = File(dir, "$h.blob").readBytes()
        assertFalse(String(raw, Charsets.ISO_8859_1).contains("AAAAAAAAAAAAAAAA"))
        assertTrue(dir.listFiles()!!.none { it.name.endsWith(".tmp") })
    }

    @Test fun seekingReadsFromAnOffsetAcrossChunks() {
        val b = bytes(AttBlobStore.CHUNK * 2 + 500)
        val h = put(b)
        val at = AttBlobStore.CHUNK - 10L
        assertArrayEquals(b.copyOfRange(at.toInt(), b.size), store.open(h, at).use { it.readBytes() })
        store.open(h).use { r -> r.seek(b.size - 5L); assertArrayEquals(b.copyOfRange(b.size - 5, b.size), r.readBytes()) }
    }

    @Test fun aFlippedBitIsDetected() {
        val b = bytes(3000)
        val h = put(b)
        val f = File(dir, "$h.blob")
        RandomAccessFile(f, "rw").use { it.seek(AttBlobStore.HEADER + 10L); val x = it.read(); it.seek(AttBlobStore.HEADER + 10L); it.write(x xor 1) }
        assertFalse(store.verify(h))
        try { read(h); fail() } catch (e: AttException) { assertEquals("unreadable", e.code) }
    }

    @Test fun aTruncatedOrExtendedFileIsNotABlob() {
        val h = put(bytes(2000))
        val f = File(dir, "$h.blob")
        RandomAccessFile(f, "rw").use { it.setLength(f.length() - 1) }
        assertNull(store.size(h))
        assertFalse(store.has(h))
    }

    @Test fun aBlobCopiedUnderAnotherNameFailsItsTag() {
        val b = bytes(2000)
        val h = put(b)
        val other = "0".repeat(64)
        File(dir, "$h.blob").copyTo(File(dir, "$other.blob"))
        assertFalse("the last chunk is bound to its name", store.verify(other))
    }

    @Test fun overTheLimitIsRefusedNeverTruncated() {
        try { put(bytes(1001), 1000); fail() } catch (e: AttException) { assertEquals("toolarge", e.code) }
        assertEquals(0, dir.listFiles()!!.size)
        put(bytes(1000), 1000)
    }

    @Test fun aWrongHashOrSizeIsRefusedAndLeavesNothing() {
        val b = bytes(2000)
        try { store.put(ByteArrayInputStream(b), 1 shl 20, expectedHash = "1".repeat(64)); fail() } catch (e: AttException) { assertEquals("mismatch", e.code) }
        try { store.put(ByteArrayInputStream(b), 1 shl 20, expectedHash = sha(b), expectedSize = 1999); fail() } catch (e: AttException) { assertEquals("mismatch", e.code) }
        assertEquals(0, dir.listFiles()!!.size)
        assertEquals(sha(b), store.put(ByteArrayInputStream(b), 1 shl 20, expectedHash = sha(b), expectedSize = 2000))
    }

    @Test fun quotaIsCountedAndTheCapRefuses() {
        put(bytes(1000, 1)); put(bytes(500, 2))
        assertEquals(1500L, store.used())
        try { store.put(ByteArrayInputStream(bytes(600, 3)), 1 shl 20, cap = 2000); fail() } catch (e: AttException) { assertEquals("full", e.code) }
        assertEquals(1500L, store.used())
        store.put(ByteArrayInputStream(bytes(500, 4)), 1 shl 20, cap = 2000)
        assertEquals(2000L, store.used())
    }

    @Test fun theSameContentIsStoredOnce() {
        val b = bytes(900)
        assertEquals(put(b), put(b))
        assertEquals(1, store.list().size)
    }

    @Test fun deleteAndTempCleanup() {
        val h = put(bytes(10))
        File(dir, "x.tmp").writeText("leftover")
        store.clearTemp()
        assertTrue(store.delete(h))
        assertEquals(emptyList<String>(), store.list())
        assertEquals(0, dir.listFiles()!!.size)
    }

    @Test fun readAllIsBoundedAndAMissingBlobIsGone() {
        val h = put(bytes(100))
        assertEquals(100, store.readAll(h, 100)!!.size)
        assertNull(store.readAll(h, 99))
        try { store.open("2".repeat(64)); fail() } catch (e: AttException) { assertEquals("gone", e.code) }
    }
}
