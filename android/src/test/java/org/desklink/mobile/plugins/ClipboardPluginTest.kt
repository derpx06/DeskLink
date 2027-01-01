package org.desklink.mobile.plugins

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.mockk.every
import io.mockk.mockk
import io.mockk.mockkObject
import io.mockk.mockkStatic
import io.mockk.spyk
import io.mockk.verify
import org.junit.After
import org.junit.Assert
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.clipboard.ClipboardListener
import org.desklink.mobile.plugins.clipboard.ClipboardPlugin

@RunWith(AndroidJUnit4::class)
class ClipboardPluginTest {
    private lateinit var clipboardPlugin: ClipboardPlugin
    private lateinit var clipboardListener: ClipboardListener
    private lateinit var context: Application
    private lateinit var device: Device
    private var packet: NetworkPacket? = null

    @Before
    fun setup() {
        context = ApplicationProvider.getApplicationContext()

        val realListener = ClipboardListener.instance(context)
        clipboardListener = spyk(realListener)

        mockkObject(ClipboardListener.Companion)
        every { ClipboardListener.instance(context) } returns clipboardListener
        // The copy under test is this phone's own unless a test says otherwise (the listener outlives each test).
        every { clipboardListener.fromPeer } returns false

        device = mockk {
            every { name } returns "Desk"
            every { sendPacket(any()) } answers {
                packet = arg<NetworkPacket>(0)
            }
            every { sendPacket(any(), any()) } answers {
                packet = arg<NetworkPacket>(0)
            }
        }

        clipboardPlugin = ClipboardPlugin().apply {
            setContext(context, device)
        }
    }

    @After
    fun cleanup() {
        packet = null // Remove old capture packet
        io.mockk.unmockkAll() // the object/static mocks must not leak into the next test class
    }

    @Test
    fun aPasswordSentByHandDoesNotFollowToTheNextComputerThatConnects() {
        every { clipboardListener.currentContent } returns "secret"
        every { clipboardListener.currentSensitive } returns true
        clipboardPlugin.onFeatureReady()
        Assert.assertNull(packet)
        every { clipboardListener.currentSensitive } returns false
        clipboardPlugin.onFeatureReady()
        assertEquals("secret", packet?.getString("content"))
    }

    @Test
    fun anImageCopyIsNeverSentAsTextOnConnectNorPreviewedAsText() {
        // The image's dedupe key ("image:<uri>") once rode the connect packet as clipboard text and replaced the desk's copy.
        clipboardListener.setImage(android.net.Uri.parse("content://org.desklink.test/clip/1"))
        clipboardPlugin.onFeatureReady()
        Assert.assertNull("an image copy goes as a file, never as text", packet)
        Assert.assertNull(clipboardListener.preview())
    }

    @Test
    fun aCopyReadAtAppStartKeepsItsOwnCopyTime() {
        // Every app start reads the clipboard; stamped "now", the phone's old copy replaced a newer copy on the laptop.
        assertEquals(1_000L, clipboardListener.readStamp(stamp = 1_000L, seenAt = 0L, now = 9_000_000L))
        // Without the clip's own stamp: when the change was seen, never the read time when that is known.
        assertEquals(2_000L, clipboardListener.readStamp(stamp = 0L, seenAt = 2_000L, now = 9_000_000L))
        // Neither known (a fresh process on Android 7): unknown, which the desk never places over its own copy.
        assertEquals(0L, clipboardListener.readStamp(stamp = 0L, seenAt = 0L, now = 9_000_000L))
    }

    @Test
    fun theConnectPacketCarriesWhenTheCopyWasMadeNotWhenItWasRead() {
        val cm = context.getSystemService(android.content.ClipboardManager::class.java)
        cm.setPrimaryClip(android.content.ClipData.newPlainText("t", "made before the app looked"))
        clipboardListener.clipChangedForTest()
        val copiedAt = clipboardListener.copiedAt
        Thread.sleep(50)
        val readAt = System.currentTimeMillis()
        clipboardListener.readNow()
        clipboardPlugin.onFeatureReady()
        val sent = checkNotNull(packet)
        assertEquals("desklink.clipboard.connect", sent.type)
        val timestamp = sent.getLong("timestamp")
        Assert.assertTrue("stamped $timestamp: the copy ($copiedAt), not the read ($readAt)", timestamp in 1..copiedAt)
        assertEquals(timestamp, sent.getLong("copiedAt"))
    }

    @Test
    fun aFreshProcessWithNoCopyTimeNeverAutoSendsWhatWasAlreadyThere() {
        // Android 7: no clip stamp, nothing copied since the process started.
        Assert.assertFalse(clipboardListener.autoSendable(previous = null, stamp = 0L, seenAt = 0L))
        Assert.assertTrue(clipboardListener.autoSendable(previous = null, stamp = 0L, seenAt = 5L))
        Assert.assertTrue(clipboardListener.autoSendable(previous = null, stamp = 5L, seenAt = 0L))
        Assert.assertTrue(clipboardListener.autoSendable(previous = "older", stamp = 0L, seenAt = 0L))
    }

    // REMOTE -> LOCAL

    @Test
    fun testReceiveAndApplyClipboardUpdate() {
        val content = "Gr5hDjL68YQKfH6pez7n59Dm6"
        val packet = NetworkPacket("desklink.clipboard").apply {
            set("content", content)
        }

        Assert.assertTrue(clipboardPlugin.onPacketReceived(packet))

        // Verify that the clipboard content has been set
        verify(exactly = 1) { clipboardListener.setText(content) }
    }

    @Test
    fun aDeskCopyOlderThanThePhonesOwnIsLeftAlone() {
        val now = System.currentTimeMillis()
        every { clipboardListener.ownCopyAt() } returns now
        fun desk(text: String, agoMs: Long?) = NetworkPacket("desklink.clipboard").apply {
            set("content", text)
            agoMs?.let { set("copiedAgoMs", it) }
        }
        Assert.assertTrue(clipboardPlugin.onPacketReceived(desk("old", 60_000)))
        verify(exactly = 0) { clipboardListener.setText("old") }
        // Within what two clocks may differ, newer, and with no time (an older desk, "Send clipboard"): taken.
        clipboardPlugin.onPacketReceived(desk("close", 5_000))
        clipboardPlugin.onPacketReceived(desk("newer", 1))
        clipboardPlugin.onPacketReceived(desk("untimed", null))
        for (text in listOf("close", "newer", "untimed")) verify(exactly = 1) { clipboardListener.setText(text) }
    }

    @Test
    fun aDeskWithClipboardSharingOffIsKnownToIgnoreAndAnUnknownOneIsNot() {
        val off = org.desklink.mobile.plugins.desksettings.DeskSettingsState(
            keepAwake = false, clipboard = false, notifications = true, relayConfigured = false, relay = false, commandAlerts = true, unlockNearby = false,
        )
        Assert.assertTrue(ClipboardPlugin.ignores(off))
        Assert.assertFalse(ClipboardPlugin.ignores(off.copy(clipboard = true)))
        Assert.assertFalse(ClipboardPlugin.ignores(null))
    }

    @Test
    fun aClipboardPacketWithoutTextNeverBlanksTheClipboard() {
        Assert.assertFalse(clipboardPlugin.onPacketReceived(NetworkPacket("desklink.clipboard")))
        Assert.assertFalse(clipboardPlugin.onPacketReceived(NetworkPacket("desklink.clipboard").apply { set("content", "") }))
        verify(exactly = 0) { clipboardListener.setText(any()) }
    }

    @Test
    fun aConnectPacketWithEmptyTextNeverBlanksTheClipboard() {
        every { clipboardListener.updateTimestamp } returns 0L
        val blank = NetworkPacket("desklink.clipboard.connect").apply {
            set("content", "")
            set("timestamp", System.currentTimeMillis())
        }
        clipboardPlugin.onPacketReceived(blank)
        verify(exactly = 0) { clipboardListener.setText(any()) }
    }

    @Test
    fun testReceiveAndDiscardClipboardUpdateTimestampZero() {
        val content = "DLWq7RvblSa6zFPrwLjs9JAdA"
        val timestamp = System.currentTimeMillis()
        val packet = NetworkPacket("desklink.clipboard.connect").apply {
            set("content", content)
            set("timestamp", timestamp)
        }

        every { clipboardListener.updateTimestamp } returns 0L // Existing timestamp is invalid

        Assert.assertTrue(clipboardPlugin.onPacketReceived(packet))

        // Verify that the clipboard content is updated
        verify(exactly = 1) { clipboardListener.setText(content) }
    }

    @Test
    fun testReceiveAndDiscardClipboardUpdateTimestampOld() {
        val content = "2aZB2x22brdYSubSPPDr864LW"
        val timestamp = System.currentTimeMillis() - 1000 // Simulating an older timestamp
        val packet = NetworkPacket("desklink.clipboard.connect").apply {
            set("content", content)
            set("timestamp", timestamp)
        }

        every { clipboardListener.updateTimestamp } returns timestamp + 1000

        Assert.assertFalse(clipboardPlugin.onPacketReceived(packet))

        // Verify that the clipboard content is NOT updated
        verify(exactly = 0) { clipboardListener.setText(content) }
    }

    @Test(expected = UnsupportedOperationException::class)
    fun testReceiveInvalidPacket() {
        val invalidPacket = NetworkPacket("invalid.type")
        clipboardPlugin.onPacketReceived(invalidPacket) // Should throw exception
    }

    // LOCAL -> REMOTE

    @Test
    fun testOnCreate() {
        val content = "B7n30xe0NNO6Y1J7PXOFj6pGd"
        every { clipboardListener.currentContent } returns content
        every { clipboardListener.updateTimestamp } returns 0L

        Assert.assertTrue(clipboardPlugin.onCreate())

        val sentPacket = checkNotNull(packet)
        Assert.assertEquals("desklink.clipboard.connect", sentPacket.type)
        Assert.assertEquals(0, sentPacket.getLong("timestamp"))
        Assert.assertEquals(content, sentPacket.getString("content"))
    }

    @Test
    fun testPropagateClipboard() {
        val content = "llY3kfZNhPur9ldTWEuHQBHPC"
        every { clipboardListener.currentContent } returns content

        clipboardPlugin.propagateClipboard(content)

        val sentPacket = checkNotNull(packet)
        Assert.assertEquals("desklink.clipboard", sentPacket.type)
        Assert.assertEquals(content, sentPacket.getString("content"))
    }

    // W11: every outgoing clipboard packet carries when it was copied, never later than now (shared fixture clipboard_bodies.json).
    private fun cases() = org.json.JSONObject(javaClass.getResourceAsStream("/shared/clipboard_bodies.json")!!.bufferedReader().readText())
        .getJSONArray("cases").let { a -> (0 until a.length()).map { a.getJSONObject(it) } }

    @Test
    fun everyOutgoingClipboardPacketCarriesWhenItWasCopied() {
        for (case in cases()) {
            val now = System.currentTimeMillis()
            packet = null
            when (case.getString("type")) {
                "desklink.clipboard" -> clipboardPlugin.propagateClipboard(case.getString("content"), now - case.getLong("copiedAtMsBeforeNow"))
                "desklink.clipboard.connect" -> {
                    every { clipboardListener.currentContent } returns case.getString("content")
                    every { clipboardListener.updateTimestamp } returns now - case.getLong("timestampMsBeforeNow")
                    clipboardPlugin.onFeatureReady()
                }
                else -> {
                    packet = org.desklink.mobile.plugins.clipboard.ClipboardImages.packet(ByteArray(8), now - case.getLong("copiedAtMsBeforeNow"))
                }
            }
            val sent = checkNotNull(packet) { case.getString("name") }
            assertEquals(case.getString("name"), case.getString("type"), sent.type)
            val keys = case.getJSONArray("expectKeys")
            for (i in 0 until keys.length()) Assert.assertTrue("${case.getString("name")} has ${keys.getString(i)}", sent.has(keys.getString(i)))
            val copiedAt = sent.getLong("copiedAt")
            Assert.assertTrue("${case.getString("name")}: copiedAt $copiedAt is not in the future", copiedAt in 1..System.currentTimeMillis())
            if (case.has("expectCopiedAtMsBeforeNow")) Assert.assertTrue(now - copiedAt <= 2_000)
            if (case.optBoolean("copiedAtEqualsTimestamp")) assertEquals(sent.getLong("timestamp"), copiedAt)
            if (case.has("copiedAtMsBeforeNow") && !case.has("expectCopiedAtMsBeforeNow")) assertEquals(now - case.getLong("copiedAtMsBeforeNow"), copiedAt)
        }
    }

    @Test
    fun theCopyTimeIsTheClipsOwnStampThenWhenItWasSeenAndNeverInTheFuture() {
        assertEquals(1_000L, ClipboardListener.CopyTime.of(clipStamp = 1_000, seenAt = 2_000, now = 5_000))
        assertEquals(2_000L, ClipboardListener.CopyTime.of(0, 2_000, 5_000))
        assertEquals(5_000L, ClipboardListener.CopyTime.of(0, 0, 5_000))
        assertEquals(5_000L, ClipboardListener.CopyTime.of(9_999, 0, 5_000))
        // The system clock was set back after a copy was sent at 8_000: the next copy time does not go below it.
        assertEquals(8_000L, ClipboardListener.CopyTime.of(clipStamp = 0, seenAt = 0, now = 3_000, lastSent = 8_000))
        assertEquals(8_000L, ClipboardListener.CopyTime.of(clipStamp = 2_000, seenAt = 0, now = 3_000, lastSent = 8_000))
        assertEquals("a later copy is later", 9_000L, ClipboardListener.CopyTime.of(0, 0, 9_000, lastSent = 8_000))
        assertEquals("the packet keeps the floor too", 8_000L, ClipboardPlugin.plainPacket("x", copiedAt = 2_000, now = 3_000, floor = 8_000).getLong("copiedAt"))
    }
}
