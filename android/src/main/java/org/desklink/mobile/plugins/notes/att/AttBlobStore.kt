/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Why a blob was refused; [code] is one of the codes of notes-att-v1 section 6. */
class AttException(val code: String, message: String = code) : java.io.IOException(message)

/**
 * The encrypted attachment blobs (notes-att-v1 section 4): `<dir>/<sha256>.blob`, AES-256-GCM in 1 MiB chunks so a send can
 * seek and a thumbnail needs one chunk. The key comes from [key] (the shelf's Keystore key in the app). Plaintext exists only
 * in memory here; nothing is written unsealed.
 */
class AttBlobStore(private val dir: File, private val key: () -> SecretKey) {
    private val random = SecureRandom()

    init {
        dir.mkdirs()
    }

    private fun file(hash: String) = File(dir, "$hash.blob")

    fun has(hash: String): Boolean = size(hash) != null

    /** The plaintext size from the file's own length, or null when absent or not a whole blob (not decrypted). */
    fun size(hash: String): Long? {
        val f = file(hash).takeIf { it.isFile } ?: return null
        return runCatching {
            RandomAccessFile(f, "r").use { raf ->
                val h = readHeader(raf) ?: return null
                h.size.takeIf { f.length() == blobLength(it) }
            }
        }.getOrNull()
    }

    /** Hashes of every whole blob. */
    fun list(): List<String> = dir.listFiles { x -> x.name.endsWith(".blob") && x.name.length == 64 + 5 }.orEmpty()
        .map { it.name.removeSuffix(".blob") }.filter { size(it) != null }

    /** Sum of the plaintext sizes. */
    fun used(): Long = list().sumOf { size(it) ?: 0L }

    /** The blob was written or put again within [ms] of [now]: whoever put it may not have saved its reference yet. */
    fun touchedWithin(hash: String, ms: Long, now: Long = System.currentTimeMillis()): Boolean = now - file(hash).lastModified() < ms

    fun delete(hash: String): Boolean = file(hash).delete()

    /** Removes leftovers of interrupted writes. */
    fun clearTemp() {
        dir.listFiles { x -> x.name.endsWith(".tmp") }?.forEach { it.delete() }
    }

    /**
     * Streams [input] into a new blob, hashing as it goes, and returns its SHA-256. Throws [AttException]: `toolarge` over
     * [maxBytes] (never truncates), `mismatch` when [expectedHash]/[expectedSize] differ, `full` when the store would pass
     * [cap]. The temp file is deleted on any failure.
     */
    fun put(input: InputStream, maxBytes: Long, expectedHash: String? = null, expectedSize: Long? = null, cap: Long = Long.MAX_VALUE): String {
        val tmp = File(dir, UUID.randomUUID().toString() + ".tmp")
        var done = false
        try {
            val md = MessageDigest.getInstance("SHA-256")
            val prefix = ByteArray(8).also(random::nextBytes)
            var total = 0L
            RandomAccessFile(tmp, "rw").use { raf ->
                raf.write(header(0, prefix))
                var cur = ByteArray(CHUNK)
                var curLen = fill(input, cur)
                var index = 0
                while (true) {
                    val next = ByteArray(CHUNK)
                    val nextLen = if (curLen == CHUNK) fill(input, next) else 0
                    val last = nextLen == 0
                    total += curLen
                    if (total > maxBytes) throw AttException("toolarge")
                    if (expectedSize != null && total > expectedSize) throw AttException("mismatch")
                    md.update(cur, 0, curLen)
                    if (curLen > 0) {
                        val aad = if (last) lastAad(index, total, md.clone().let { (it as MessageDigest).digest() }) else midAad(index)
                        raf.write(seal(prefix, index, aad, cur, curLen))
                    }
                    if (last) break
                    cur = next
                    curLen = nextLen
                    index++
                }
                // A zero-length input has no chunk at all; a final chunk of zero bytes is never written.
                raf.seek(0)
                raf.write(header(total, prefix))
            }
            val hash = md.digest().joinToString("") { "%02x".format(it) }
            if (expectedHash != null && !expectedHash.equals(hash, true)) throw AttException("mismatch")
            if (expectedSize != null && expectedSize != total) throw AttException("mismatch")
            if (!tmp.exists() || tmp.length() != blobLength(total)) throw AttException("unreadable")
            val target = file(hash)
            if (size(hash) != null) { // already held: touched, so a sweep keeps it while the caller saves the note that now refers to it
                target.setLastModified(System.currentTimeMillis())
                return hash
            }
            if (used() + total > cap) throw AttException("full")
            if (!tmp.renameTo(target)) throw AttException("unreadable")
            done = true
            return hash
        } finally {
            if (!done) tmp.delete()
        }
    }

    /** A stream of the decrypted content from [offset]; throws [AttException] `unreadable` when the blob is absent or damaged. */
    fun open(hash: String, offset: Long = 0): BlobReader {
        val f = file(hash).takeIf { it.isFile } ?: throw AttException("gone")
        val raf = RandomAccessFile(f, "r")
        try {
            val h = readHeader(raf)
            if (h == null || f.length() != blobLength(h.size)) throw AttException("unreadable")
            return BlobReader(raf, h, hash, offset.coerceIn(0, h.size))
        } catch (e: Throwable) {
            raf.close()
            throw e
        }
    }

    /** The whole content, only when it is at most [max] bytes (thumbnails of small images); null otherwise or when unreadable. */
    fun readAll(hash: String, max: Int): ByteArray? {
        val n = size(hash) ?: return null
        if (n > max) return null
        return runCatching { open(hash).use { s -> ByteArrayOutputStream(n.toInt()).also { s.copyTo(it) }.toByteArray() } }.getOrNull()
    }

    /** Reads every chunk and checks its tag: true when the blob is whole and untampered. */
    fun verify(hash: String): Boolean = runCatching { open(hash).use { s -> s.copyTo(object : java.io.OutputStream() { override fun write(b: Int) {} }) }; true }.getOrDefault(false)

    internal class Header(val size: Long, val prefix: ByteArray)

    private fun header(size: Long, prefix: ByteArray): ByteArray = ByteBuffer.allocate(HEADER).apply {
        put(MAGIC); put(1); putLong(size); put(prefix); put(ByteArray(12))
    }.array()

    private fun readHeader(raf: RandomAccessFile): Header? {
        val b = ByteArray(HEADER)
        raf.seek(0)
        if (raf.read(b) != HEADER) return null
        val bb = ByteBuffer.wrap(b)
        val magic = ByteArray(4).also { bb.get(it) }
        if (!magic.contentEquals(MAGIC) || bb.get().toInt() != 1) return null
        val size = bb.getLong()
        if (size < 0) return null
        return Header(size, ByteArray(8).also { bb.get(it) })
    }

    private fun chunks(size: Long) = ((size + CHUNK - 1) / CHUNK).toInt()

    private fun blobLength(size: Long) = HEADER + size + TAG.toLong() * chunks(size)

    private fun midAad(index: Int) = ByteBuffer.allocate(5).putInt(index).put(0).array()

    private fun lastAad(index: Int, size: Long, sha: ByteArray) = ByteBuffer.allocate(5 + 8 + 32).putInt(index).put(1).putLong(size).put(sha).array()

    private fun nonce(prefix: ByteArray, index: Int) = ByteBuffer.allocate(12).put(prefix).putInt(index).array()

    private fun seal(prefix: ByteArray, index: Int, aad: ByteArray, plain: ByteArray, len: Int): ByteArray {
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key(), GCMParameterSpec(128, nonce(prefix, index))) }
        c.updateAAD(aad)
        return c.doFinal(plain, 0, len)
    }

    private fun fill(input: InputStream, buf: ByteArray): Int {
        var n = 0
        while (n < buf.size) {
            val r = input.read(buf, n, buf.size - n)
            if (r < 0) break
            n += r
        }
        return n
    }

    /** The decrypted content as a seekable stream, one chunk in memory at a time. */
    inner class BlobReader internal constructor(private val raf: RandomAccessFile, private val h: Header, hash: String, start: Long) : InputStream() {
        val length: Long get() = h.size

        fun seek(position: Long) { pos = position.coerceIn(0, h.size) }

        private var chunk: ByteArray = ByteArray(0)
        private var chunkIndex = -1
        private var pos = start
        private val sha = hash.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

        private fun load(index: Int) {
            val total = chunks(h.size)
            val plainLen = if (index == total - 1) (h.size - index.toLong() * CHUNK).toInt() else CHUNK
            val enc = ByteArray(plainLen + TAG)
            raf.seek(HEADER + index.toLong() * (CHUNK + TAG))
            raf.readFully(enc)
            val last = index == total - 1
            try {
                val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, nonce(h.prefix, index))) }
                c.updateAAD(if (last) lastAad(index, h.size, sha) else midAad(index))
                chunk = c.doFinal(enc)
            } catch (e: java.security.GeneralSecurityException) {
                throw AttException("unreadable", "chunk $index failed its tag")
            }
            chunkIndex = index
        }

        override fun read(): Int {
            val one = ByteArray(1)
            return if (read(one, 0, 1) < 0) -1 else one[0].toInt() and 0xff
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (len == 0) return 0
            if (pos >= h.size) return -1
            val index = (pos / CHUNK).toInt()
            if (index != chunkIndex) load(index)
            val inChunk = (pos - index.toLong() * CHUNK).toInt()
            val n = minOf(len, chunk.size - inChunk)
            System.arraycopy(chunk, inChunk, b, off, n)
            pos += n
            return n
        }

        override fun close() = raf.close()
    }

    companion object {
        const val CHUNK = 1024 * 1024
        const val TAG = 16
        const val HEADER = 33
        private val MAGIC = "DLAB".toByteArray()
    }
}
