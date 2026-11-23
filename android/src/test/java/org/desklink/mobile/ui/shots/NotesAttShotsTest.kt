/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import org.desklink.mobile.plugins.notes.NoteMeta
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.NotesUi
import org.desklink.mobile.plugins.notes.att.AttBlobStore
import org.desklink.mobile.plugins.notes.att.AttHub
import org.desklink.mobile.plugins.notes.att.AttManifest
import org.desklink.mobile.plugins.notes.att.AttProgress
import org.desklink.mobile.plugins.notes.att.AttRef
import org.desklink.mobile.plugins.notes.att.AttStatus
import org.desklink.mobile.plugins.notes.att.Attachments
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import javax.crypto.spec.SecretKeySpec

/** A note with an image, a file chip, a video, a voice note, and the syncing and failed states: phone, tablet, big font, RTL. */
abstract class NotesAttShots : ShotTest() {
    private val ctx get() = compose.activity
    open val pane = false
    private lateinit var dir: File
    private lateinit var store: AttBlobStore

    @Before fun setUp() {
        dir = File.createTempFile("attshots", "d").also { it.delete(); it.mkdirs() }
        store = AttBlobStore(dir) { SecretKeySpec(ByteArray(32) { 3 }, "AES") }
        Attachments.override = store
        AttStatus.clear()
        NotesStore.with(ctx) { s -> s.notes.clear(); s.snippets.clear(); Unit to true }
    }

    @After fun tearDown() {
        Attachments.override = null
        AttHub.connectedForTest = null
        AttStatus.clear()
        dir.deleteRecursively()
    }

    private fun jpeg(w: Int, h: Int): ByteArray {
        val b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val p = Paint().apply { shader = LinearGradient(0f, 0f, w.toFloat(), h.toFloat(), intArrayOf(0xFF2E7BD6.toInt(), 0xFFE8A33D.toInt(), 0xFF3AA17E.toInt()), null, Shader.TileMode.CLAMP) }
        Canvas(b).drawRect(0f, 0f, w.toFloat(), h.toFloat(), p)
        return ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.JPEG, 80, it) }.toByteArray()
    }

    private data class Item(val name: String, val mime: String, val bytes: ByteArray, val d: Long? = null, val stored: Boolean = true)

    private fun note(items: List<Item>, title: String = "Trip to the lake"): String {
        val id = NotesStore.newNote(ctx, title, "")!!
        var meta = NoteMeta.EMPTY
        val lines = mutableListOf("Packed list and the photos from the weekend.", "")
        items.forEachIndexed { i, it ->
            val h = if (it.stored) store.put(ByteArrayInputStream(it.bytes), 100L shl 20) else "%064x".format(i + 1)
            val entry = mutableMapOf<String, Any?>("n" to it.name, "s" to it.bytes.size.toLong(), "m" to it.mime)
            it.d?.let { d -> entry["d"] = d }
            meta = AttManifest.add(meta, h, entry, 1L)!!
            lines += AttRef.forEntry(h, entry).line()
        }
        lines += ""
        lines += "Back on Monday."
        NotesStore.editMetaWith(ctx, id) { meta }
        NotesStore.editNote(ctx, id) { it.copy(body = lines.joinToString("\n")) }
        return id
    }

    private fun editor(id: String) = @Composable {
        remember { NotesUi(ctx, mutableStateOf(id)) }.Editor(id, embedded = pane, inPane = pane) {}
    }

    private val photo get() = Item("lake-sunrise.jpg", "image/jpeg", jpeg(1200, 800))
    private val pdf get() = Item("Tickets and booking confirmation.pdf", "application/pdf", ByteArray(2_400_000) { 1 })
    private val video get() = Item("waterfall.mp4", "video/mp4", ByteArray(8_000_000) { 2 }, d = 83_000)
    private val voice get() = Item("Voice 14 Nov.m4a", "audio/mp4", ByteArray(300_000) { 4 }, d = 42_000)

    @Test fun media() = shoot("att-media", editor(note(listOf(photo, pdf, video, voice))))

    @Test fun syncing() {
        AttHub.connectedForTest = true
        val id = note(listOf(photo, pdf.copy(stored = false), video.copy(stored = false)), "Syncing from the computer")
        val h = AttManifest.live(NotesStore.note(ctx, id)!!.meta).keys.toList()
        AttStatus.set(h[1], AttProgress(AttProgress.State.RECEIVING, 1_200_000, 2_400_000))
        AttStatus.set(h[2], AttProgress(AttProgress.State.WAITING, 0, 8_000_000))
        shoot("att-syncing", editor(id))
    }

    @Test fun failed() {
        AttHub.connectedForTest = true
        val id = note(listOf(photo.copy(stored = false), pdf), "A file that could not sync")
        val h = AttManifest.live(NotesStore.note(ctx, id)!!.meta).keys.toList()
        AttStatus.set(h[0], AttProgress(AttProgress.State.FAILED, 0, 100))
        shoot("att-failed", editor(id))
    }

    @Test fun waitingForAComputer() {
        val id = note(listOf(photo.copy(stored = false), pdf.copy(stored = false)), "Nothing connected")
        shoot("att-waiting", editor(id))
    }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class NotesAttPhoneShots : NotesAttShots() { override val form = "p412" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w412dp-h900dp-xxhdpi")
class NotesAttFont20Shots : NotesAttShots() {
    override val form = "p412-f20"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1100dp-h800dp-xhdpi")
class NotesAttTabletShots : NotesAttShots() {
    override val form = "sw840l"
    override val pane = true
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "ldrtl-w360dp-h900dp-xhdpi")
class NotesAttRtlShots : NotesAttShots() {
    override val form = "rtl"
    override val rtl = true
}
