/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import javax.crypto.spec.SecretKeySpec
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AttKeyTest {
    private val wrap = SecretKeySpec(ByteArray(32) { it.toByte() }, "AES")
    private val other = SecretKeySpec(ByteArray(32) { (it + 1).toByte() }, "AES")
    private fun file() = java.io.File.createTempFile("attkey", ".sealed").also { it.delete() }

    @Test fun theSameKeyComesBackAndItIsNotStoredInTheClear() {
        val f = file()
        val first = AttKey.load(f) { wrap }
        assertEquals(32, first.encoded.size)
        assertArrayEquals(first.encoded, AttKey.load(f) { wrap }.encoded)
        val raw = f.readBytes()
        assertFalse("the file holds the sealed key, not the key", raw.toList().windowed(32).any { it == first.encoded.toList() })
    }

    @Test fun aKeyThatCannotBeOpenedIsReplacedNotFatal() {
        val f = file()
        val first = AttKey.load(f) { wrap }
        val second = AttKey.load(f) { other }
        assertNotEquals(first.encoded.toList(), second.encoded.toList())
        assertArrayEquals(second.encoded, AttKey.load(f) { other }.encoded)
        f.writeBytes(byteArrayOf(1, 2, 3))
        assertEquals(32, AttKey.load(f) { wrap }.encoded.size)
    }

    @Test fun aTransientFailureNeverReplacesTheKey() {
        val f = file()
        val first = AttKey.load(f) { wrap }
        val before = f.readBytes()
        val failed = runCatching { AttKey.load(f) { throw java.security.KeyStoreException("not ready yet") } }
        assertTrue(failed.isFailure)
        assertArrayEquals("the sealed key is untouched", before, f.readBytes())
        assertArrayEquals(first.encoded, AttKey.load(f) { wrap }.encoded)
    }
}
