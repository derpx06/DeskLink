/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.File

class AttImagesTest {
    @Test fun everyStillFormatThatCarriesMetadataIsReencoded() {
        for (m in listOf("image/jpeg", "image/png", "image/heic", "image/webp", "image/avif", "image/tiff")) assertTrue(m, AttImages.mustReencode(m))
        assertFalse(AttImages.mustReencode("image/gif"))
    }

    @Test fun anUndecodableTiffIsRefusedNotStoredWithItsLocation() {
        val dir = File.createTempFile("att", "dir").also { it.delete(); it.mkdirs() }
        try {
            val store = AttBlobStore(dir) { javax.crypto.spec.SecretKeySpec(ByteArray(32), "AES") }
            val picked = Picked("scan.tiff", "image/tiff", 8) { ByteArrayInputStream(ByteArray(8)) }
            val r = AttImport.ingest(store, org.desklink.mobile.plugins.notes.NoteMeta.EMPTY, picked, 1L, object : ImageProcessor {
                override fun process(mime: String, open: () -> java.io.InputStream): ProcessedImage? = null
                override fun mustReencode(mime: String) = true
            })
            assertEquals("unreadable", (r as AttImport.Result.Refused).code)
            assertEquals(emptyList<String>(), store.list())
        } finally { dir.deleteRecursively() }
    }
}
