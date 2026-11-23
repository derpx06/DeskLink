/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import java.io.File
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * The key the attachment blobs are sealed with. A hardware-backed Keystore key refuses any initialisation vector the caller
 * supplies (it makes its own), but the blob chunks derive their nonces (so a send can seek and resume). So the blobs use a random
 * 256-bit data key, and the Keystore key only seals that one key at rest: `<file>` is `iv(12) + AES-GCM(data key)`. Lose the
 * wrapping key and the blobs are unreadable, as the shelf is; they come again from the computer.
 */
internal object AttKey {
    private const val IV = 12

    /**
     * The data key kept in [file], made and sealed with [wrap] when there is none, or when the file can never be opened (too short, or the
     * wrapping key is a new one so its tag fails). A transient error (Keystore not ready, an IO error) is thrown and tried again by the next
     * caller: making a new key then would orphan every blob already stored.
     */
    fun load(file: File, wrap: () -> SecretKey): SecretKey {
        val wrapKey = wrap()
        try { open(file, wrapKey)?.let { return it } } catch (_: javax.crypto.AEADBadTagException) { /* a different wrapping key: the old blobs are gone with it */ }
        val fresh = ByteArray(32).also(SecureRandom()::nextBytes)
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, wrapKey) }
        val sealed = c.iv + c.doFinal(fresh)
        file.parentFile?.mkdirs()
        val tmp = File(file.parentFile, file.name + ".tmp")
        tmp.writeBytes(sealed)
        java.nio.file.Files.move(tmp.toPath(), file.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING, java.nio.file.StandardCopyOption.ATOMIC_MOVE)
        return SecretKeySpec(fresh, "AES")
    }

    private fun open(file: File, wrap: SecretKey): SecretKey? {
        val b = file.takeIf { it.isFile }?.readBytes()?.takeIf { it.size > IV } ?: return null
        val c = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, wrap, GCMParameterSpec(128, b, 0, IV)) }
        return SecretKeySpec(c.doFinal(b, IV, b.size - IV), "AES")
    }
}
