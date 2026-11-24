/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import org.desklink.mobile.plugins.notes.AttLimits
import java.io.ByteArrayOutputStream
import java.io.InputStream

/** Photos for notes: always re-encoded, so location and camera data never leave the phone (decision of notes-att-v1 section 6). */
object AttImages : ImageProcessor {
    private val STILL = setOf("image/jpeg", "image/jpg", "image/png", "image/heic", "image/heif", "image/bmp", "image/webp", "image/avif", "image/tiff")

    /** A picture of these types carries camera and location data: it is never stored as it came, only re-encoded (or refused). */
    override fun mustReencode(mime: String) = mime in STILL

    /** [w]x[h] scaled down so the long edge is at most [max]; unchanged when smaller. */
    fun scaledSize(w: Int, h: Int, max: Int = AttLimits.PHOTO_MAX_EDGE_PX): Pair<Int, Int> {
        val long = maxOf(w, h)
        if (long <= max) return w to h
        val f = max.toDouble() / long
        return maxOf(1, Math.round(w * f).toInt()) to maxOf(1, Math.round(h * f).toInt())
    }

    /** The power of two to subsample by so the decode is not smaller than the target. */
    fun sampleFor(w: Int, h: Int, max: Int = AttLimits.PHOTO_MAX_EDGE_PX): Int {
        var s = 1
        while (maxOf(w, h) / (s * 2) >= max) s *= 2
        return s
    }

    override fun process(mime: String, open: () -> InputStream): ProcessedImage? {
        if (mime !in STILL) return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open().use { BitmapFactory.decodeStream(it, null, bounds) }
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        val opts = BitmapFactory.Options().apply { inSampleSize = sampleFor(bounds.outWidth, bounds.outHeight) }
        val decoded = open().use { BitmapFactory.decodeStream(it, null, opts) } ?: return null
        val rotation = runCatching { open().use { orientationDegrees(ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) } }.getOrDefault(0)
        val (tw, th) = scaledSize(decoded.width, decoded.height)
        var bmp = decoded
        if (tw != bmp.width || th != bmp.height) bmp = Bitmap.createScaledBitmap(bmp, tw, th, true)
        if (rotation != 0) bmp = Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, Matrix().apply { postRotate(rotation.toFloat()) }, true)
        val png = bmp.hasAlpha() && mime == "image/png"
        val out = ByteArrayOutputStream()
        bmp.compress(if (png) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 85, out)
        return ProcessedImage(out.toByteArray(), if (png) "image/png" else "image/jpeg")
    }

    private fun orientationDegrees(o: Int) = when (o) {
        ExifInterface.ORIENTATION_ROTATE_90 -> 90
        ExifInterface.ORIENTATION_ROTATE_180 -> 180
        ExifInterface.ORIENTATION_ROTATE_270 -> 270
        else -> 0
    }
}
