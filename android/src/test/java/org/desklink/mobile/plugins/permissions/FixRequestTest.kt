/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import androidx.test.core.app.ApplicationProvider
import io.mockk.every
import io.mockk.mockk
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.Device
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.desksettings.AskBook
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.plugins.notifications.NotificationsPlugin
import org.desklink.mobile.protocol.desklinkv9.Caps
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

/** `desklink.fix.request` (docs/HEALTH.md sections 4 to 6): a request is a prompt, never a change; the limits; the answers. */
@RunWith(RobolectricTestRunner::class)
class FixRequestTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val sent = java.util.concurrent.CopyOnWriteArrayList<NetworkPacket>()
    private val enabled: MutableSet<String> = java.util.concurrent.ConcurrentHashMap.newKeySet()
    private lateinit var device: Device
    private lateinit var plugin: PermissionsPlugin

    @Before
    fun setUp() {
        shadowOf(app).grantPermissions(android.Manifest.permission.POST_NOTIFICATIONS)
        device = mockk(relaxed = true)
        every { device.deviceId } returns DESK
        every { device.name } returns "Workbench"
        every { device.isPaired } returns true
        every { device.hasActiveWebRtcFeatureTransport } returns true
        every { device.sendPacket(any()) } answers { sent += firstArg<NetworkPacket>() }
        every { device.sendPacket(any(), any()) } answers { sent += firstArg<NetworkPacket>() }
        every { device.isPluginEnabled(any()) } answers { firstArg<String>() in enabled }
        plugin = PermissionsPlugin().also { it.setContext(app, device) }
        every { device.getPlugin(any<Class<Plugin>>()) } returns null
        every { device.getPlugin(PermissionsPlugin::class.java) } answers { plugin }
        DeskLinkApplication.getInstance().devices[DESK] = device
        FixNotices.gate.keys().forEach(FixNotices.gate::cleared)
        PeerPermissions.clear()
    }

    @After
    fun tearDown() {
        DeskLinkApplication.getInstance().devices.remove(DESK)
        FixPrompts.forgetAll(app, DESK)
        FixPrompts.gate.forget(DESK)
        PeerPermissions.clear()
    }

    private fun notices(): List<Notification> = shadowOf(app.getSystemService(NotificationManager::class.java)).allNotifications

    private fun reports() = sent.filter { it.type == DeskLinkProtocol.PACKET_TYPE_PERMISSIONS }

    private fun request(f: String, id: String, fix: String, n: Long = 1) = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST).apply {
        this["f"] = f
        this["id"] = id
        this["fix"] = fix
        this["n"] = n
    }

    private fun notificationsOnWithoutListener() {
        enabled += Plugin.getPluginKey(NotificationsPlugin::class.java)
    }

    // ---- the pure parts ----

    @Test
    fun aRequestIsDecidedFromTheClosedTablesOnly() {
        fun verdict(f: String, id: String, fix: String, unmet: Set<String> = setOf("os.listener")) =
            FixRequest.decide(FixRequest(f, id, fix, 1), unmet) { false }
        assertEquals(FixRequest.Companion.Verdict.PROMPT, verdict("notifications", "os.listener", "open:listener"))
        assertEquals(FixRequest.Companion.Verdict.PROMPT, verdict("*", "os.listener", "open:listener"))
        assertEquals("already met", FixRequest.Companion.Verdict.ALREADY_FINE, verdict("notifications", "os.listener", "open:listener", unmet = emptySet()))
        assertEquals("an unknown fix", FixRequest.Companion.Verdict.UNSUPPORTED, verdict("notifications", "os.listener", "run:rm"))
        assertEquals("an unknown feature", FixRequest.Companion.Verdict.UNSUPPORTED, verdict("hologram", "os.listener", "open:listener"))
        assertEquals("an unknown requirement", FixRequest.Companion.Verdict.UNSUPPORTED, verdict("notifications", "os.nothing", "open:listener"))
        assertEquals("an id whose own fix is another", FixRequest.Companion.Verdict.UNSUPPORTED, verdict("notifications", "os.listener", "open:battery"))
        assertEquals("a fix this phone cannot show", FixRequest.Companion.Verdict.UNSUPPORTED, verdict("terminals", "terminal.access", "terminal:access"))
        assertEquals("a desk-only page", FixRequest.Companion.Verdict.UNSUPPORTED, verdict("*", "privacy.settings", "open:privacy"))
    }

    @Test
    fun aMalformedRequestHasNoShape() {
        assertNull(FixRequest.parse(JSONObject().put("f", "x y").put("id", "os.listener").put("fix", "open:listener")))
        assertNull(FixRequest.parse(JSONObject().put("f", "*").put("fix", "open:listener")))
        assertNull(FixRequest.parse(JSONObject().put("f", "*").put("id", "x".repeat(49)).put("fix", "open:listener")))
        val r = FixRequest.parse(request("notifications", "os.listener", "open:listener", 7))!!
        assertEquals(FixRequest("notifications", "os.listener", "open:listener", 7), r)
        assertEquals(Health.Fix.OPEN_LISTENER, r.fix)
    }

    @Test
    fun theReceiverDropsARepeatAndCapsAPeerAtSixAnHour() {
        var now = 1_000_000L
        val gate = FixPromptGate { now }
        assertEquals(FixPromptGate.Verdict.SHOW, gate.admit("p", "*", "a"))
        assertEquals(FixPromptGate.Verdict.REPEAT, gate.admit("p", "*", "a"))
        now += 4_999
        assertEquals(FixPromptGate.Verdict.REPEAT, gate.admit("p", "*", "a"))
        now += 1
        assertEquals("5 s later it replaces", FixPromptGate.Verdict.SHOW, gate.admit("p", "*", "a"))
        for (i in 0 until 4) assertEquals(FixPromptGate.Verdict.SHOW, gate.admit("p", "*", "b$i"))
        assertEquals("the seventh prompt of the hour", FixPromptGate.Verdict.CAPPED, gate.admit("p", "*", "c"))
        assertEquals("another peer has its own", FixPromptGate.Verdict.SHOW, gate.admit("q", "*", "c"))
        now += FixPromptGate.HOUR_MS
        assertEquals(FixPromptGate.Verdict.SHOW, gate.admit("p", "*", "c"))
    }

    @Test
    fun aProblemNotificationComesOncePerRequirementUntilItClearsOrFiveMinutesPass() {
        var now = 1_000_000L
        val gate = ProblemGate { now }
        assertTrue(gate.admit("d|glide|service.accessibility"))
        assertFalse(gate.admit("d|glide|service.accessibility"))
        assertTrue("another requirement", gate.admit("d|glide|power.battery"))
        now += ProblemGate.REASK_MS - 1
        assertFalse(gate.admit("d|glide|service.accessibility"))
        now += 1
        assertTrue("five minutes later", gate.admit("d|glide|service.accessibility"))
        gate.cleared("d|glide|service.accessibility")
        assertTrue("cleared, then back: a new problem at once", gate.admit("d|glide|service.accessibility"))
    }

    @Test
    fun notNowIsAnAnswerSoNothingAsksAgainByItself() {
        var now = 0L
        val book = AskBook { now }
        book.asked("k", delivered = true)
        assertFalse("one pending", book.mayAsk("k", manual = true))
        book.declined("k")
        assertEquals(AskBook.State.DECLINED, book.state("k"))
        now += Asks.REASK_MS * 10
        assertFalse("never by the clock after Not now", book.mayAsk("k", manual = false))
        assertTrue("a press does", book.mayAsk("k", manual = true))
    }

    @Test
    fun theCapabilityIsSentExactlyWhenBothListsHaveThePacket() {
        val t = DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST
        assertTrue(Caps.FIXREQUEST_V1 in Caps.local(setOf(t), setOf(t)))
        assertFalse(Caps.FIXREQUEST_V1 in Caps.local(setOf(t), emptySet()))
        val plugin = PermissionsPlugin()
        assertTrue(t in plugin.supportedPacketTypes && t in plugin.outgoingPacketTypes)
        assertTrue(org.desklink.mobile.webrtc.WebRtcFeatureProfile.allows(t))
    }

    // ---- receiving ----

    @Test
    fun aRequestIsOneNotificationWithFixAndNotNowAndChangesNothing() {
        notificationsOnWithoutListener()
        val before = enabled.toSet()
        assertTrue(plugin.onPacketReceived(request("notifications", "os.listener", "open:listener")))
        val n = notices().single()
        assertEquals("Workbench asks to allow notification access", n.extras.getString(Notification.EXTRA_TITLE))
        assertEquals(listOf("Fix", "Not now"), n.actions.map { it.title.toString() })
        assertTrue("Fix opens the page screen", shadowOf(n.actions[0].actionIntent).isActivityIntent)
        assertTrue("Not now is a broadcast", shadowOf(n.actions[1].actionIntent).isBroadcastIntent)
        assertEquals(Notification.VISIBILITY_PRIVATE, n.visibility)
        assertEquals("the banner lists it too", Health.Fix.OPEN_LISTENER, FixPrompts.waiting().single().fix)
        assertEquals("nothing was switched", before, enabled.toSet())
    }

    @Test
    fun aRepeatWithinFiveSecondsIsDroppedAndNeverStacks() {
        notificationsOnWithoutListener()
        repeat(10) { plugin.onPacketReceived(request("notifications", "os.listener", "open:listener", it.toLong())) }
        assertEquals(1, notices().size)
        assertEquals(1, FixPrompts.waiting().size)
    }

    @Test
    fun anUnknownFixOrFeatureIsDroppedLoggedAndAnsweredUnsupported() {
        notificationsOnWithoutListener()
        plugin.onPacketReceived(request("notifications", "os.listener", "run:rm"))
        plugin.onPacketReceived(request("hologram", "os.listener", "open:listener"))
        plugin.onPacketReceived(request("*", "privacy.settings", "open:privacy"))
        assertTrue("no prompt for any of them", notices().isEmpty() && FixPrompts.waiting().isEmpty())
        val ans = reports().last().getJSONArray("ans")!!
        assertEquals(setOf("notifications|os.listener|unsupported", "hologram|os.listener|unsupported", "*|privacy.settings|unsupported"),
            (0 until ans.length()).map { ans.getJSONObject(it).let { o -> "${o.getString("f")}|${o.getString("id")}|${o.getString("a")}" } }.toSet())
        // The report is a report: it is parsed back as one, and carries no string the sender picked beyond the echoed tokens.
        assertEquals(3, PermissionReport.parse(reports().last())!!.ans.size)
    }

    @Test
    fun aSensitiveFixHasNoFixButtonInTheShade() {
        plugin.onPacketReceived(request("control", "switch.control", "switch:control"))
        val n = notices().single()
        assertEquals("only Not now: the confirm is in the app", listOf("Not now"), n.actions.map { it.title.toString() })
    }

    @Test
    fun notNowIsReportedAsDeclinedAndTheRequestChangesNothing() {
        notificationsOnWithoutListener()
        plugin.onPacketReceived(request("notifications", "os.listener", "open:listener"))
        FixPrompts.Receiver().onReceive(
            app,
            android.content.Intent(FixPrompts.ACTION_NOT_NOW).putExtra(FixPrompts.EXTRA_DESK, DESK).putExtra(FixPrompts.EXTRA_FEATURE, "notifications").putExtra(FixPrompts.EXTRA_ID, "os.listener"),
        )
        val until = System.nanoTime() + java.util.concurrent.TimeUnit.SECONDS.toNanos(30)
        fun declined() = reports().any { r -> r.getJSONArray("ans")?.let { a -> (0 until a.length()).any { a.getJSONObject(it).getString("a") == "declined" } } == true }
        while (!declined() && System.nanoTime() < until) { org.robolectric.shadows.ShadowLooper.idleMainLooper(); Thread.sleep(20) }
        assertTrue(declined())
        assertTrue(notices().isEmpty() && FixPrompts.waiting().isEmpty())
    }

    // ---- asking ----

    private fun sentRequestNonce() = sent.last { it.type == DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST }.getLong("n", -1)

    private val peerBlocker = Health.Blocker("os.listener", Health.Side.PEER, Health.Kind.SERVICE, Health.Reason.SERVICE_OFF, Health.Fix.OPEN_LISTENER, Health.Action.ASK)

    private fun peerReport(req: List<Health.Reported>, ans: List<FixAnswer> = emptyList()) =
        PermissionReport.of(mapOf(Neutral.NOTIFICATIONS to Grant.ON), req = req, health = 1, ans = ans)

    private val peerReq = listOf(Health.Reported(Neutral.NOTIFICATIONS, "os.listener", Health.Reason.SERVICE_OFF, Health.Fix.OPEN_LISTENER))

    @Test
    fun anAskSendsTheNamedRequestOncePerRequirementAndWaits() {
        assertTrue(plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker))
        val sentRequest = sent.single { it.type == DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST }
        assertEquals("notifications", sentRequest.getString("f"))
        assertEquals("os.listener", sentRequest.getString("id"))
        assertEquals("open:listener", sentRequest.getString("fix"))
        assertTrue(sentRequest.getLong("n", -1) > 0)
        assertEquals(AskBook.State.WAITING, plugin.fixState(Neutral.NOTIFICATIONS, "os.listener"))
        assertFalse("one pending ask", plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker))
        assertEquals(1, sent.count { it.type == DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST })
    }

    @Test
    fun aBlockerThatIsNotAnAskOrIsASwitchIsNotAskedThisWay() {
        assertFalse(plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker.copy(action = Health.Action.NONE)))
        assertFalse(plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker.copy(side = Health.Side.HERE)))
        assertFalse("a switch keeps its settings ask", plugin.askFix(Neutral.CLIPBOARD, Health.Blocker("switch.clipboard", Health.Side.PEER, Health.Kind.SWITCH, Health.Reason.SWITCH_OFF, Health.Fix.SWITCH_CLIPBOARD, Health.Action.ASK)))
        assertTrue(sent.none { it.type == DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST })
    }

    @Test
    fun theAnswerIsTheRequirementGoingAwayAndItReplacesWaiting() {
        plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker)
        plugin.onPacketReceived(peerReport(peerReq).toPacket())
        assertEquals("the requirement is still there: still waiting", AskBook.State.WAITING, plugin.fixState(Neutral.NOTIFICATIONS, "os.listener"))
        plugin.onPacketReceived(peerReport(emptyList()).toPacket())
        assertNull(plugin.fixState(Neutral.NOTIFICATIONS, "os.listener"))
        assertEquals("Workbench allowed notification access", notices().last().extras.getString(Notification.EXTRA_TITLE))
    }

    @Test
    fun notNowFromThePeerIsRememberedAndNeverAskedAgainByItself() {
        plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker)
        plugin.onPacketReceived(peerReport(peerReq, listOf(FixAnswer(Neutral.NOTIFICATIONS, "os.listener", FixAnswer.Answer.DECLINED, sentRequestNonce()))).toPacket())
        assertEquals(AskBook.State.DECLINED, plugin.fixState(Neutral.NOTIFICATIONS, "os.listener"))
        assertEquals("Workbench said not now", notices().last().extras.getString(Notification.EXTRA_TITLE))
        assertFalse(plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker, manual = false))
        assertTrue("a press asks again", plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker, manual = true))
    }

    @Test
    fun anOlderPeerWithoutHealthSettlesNothing() {
        plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker)
        plugin.onPacketReceived(PermissionReport.of(mapOf(Neutral.NOTIFICATIONS to Grant.ON)).toPacket())
        assertEquals(AskBook.State.WAITING, plugin.fixState(Neutral.NOTIFICATIONS, "os.listener"))
    }

    // ---- problems on this phone ----

    @Test
    fun aPeerUsingWhatAnOsRequirementBlocksHereIsAProblemNotificationOnceWithFixHere() {
        notificationsOnWithoutListener()
        FixNotices.peerTried(app, device, DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REQUEST)
        FixNotices.peerTried(app, device, DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REQUEST)
        val n = notices().single()
        assertEquals("Notifications can't work: a DeskLink service is off on this phone", n.extras.getString(Notification.EXTRA_TITLE))
        assertEquals(listOf("Fix here"), n.actions.map { it.title.toString() })
    }

    @Test
    fun aSwitchLeftOffIsTheirChoiceNotAProblem() {
        FixNotices.peerTried(app, device, DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REQUEST)
        assertTrue(notices().isEmpty())
    }

    @Test
    fun theProblemGoesWhenItsRequirementClears() {
        notificationsOnWithoutListener()
        FixNotices.peerTried(app, device, DeskLinkProtocol.PACKET_TYPE_NOTIFICATION_REQUEST)
        assertEquals(1, notices().size)
        FixNotices.reconcile(app, device, emptyList())
        assertTrue(notices().isEmpty())
    }



    @Test
    fun overTheHourlyCapTheAskerIsToldLimitedNeverSilence() {
        notificationsOnWithoutListener()
        repeat(6) { plugin.onPacketReceived(request("notifications", "os.listener", "open:listener", it + 1L)); Thread.sleep(0) }
        // The 6 prompts of one requirement within 5 s are repeats; use distinct requirements until the cap.
        FixPrompts.gate.forget(DESK)
        val ids = listOf("os.listener", "service.accessibility", "power.battery", "power.autostart", "os.notifications", "os.dnd")
        ids.forEachIndexed { i, id -> FixPrompts.gate.admit(DESK, "*", id + i) }
        plugin.onPacketReceived(request("*", "os.listener", "open:listener", 99))
        val ans = reports().last().getJSONArray("ans")!!
        val a = ans.getJSONObject(ans.length() - 1)
        assertEquals("limited", a.getString("a"))
        assertEquals(99L, a.getLong("n"))
        assertTrue(FixAnswer.parse(ans).any { it.answer == FixAnswer.Answer.LIMITED && it.nonce == 99L })
    }

    @Test
    fun anAnswerForAnotherRequestSettlesNothing() {
        plugin.askFix(Neutral.NOTIFICATIONS, peerBlocker)
        plugin.onPacketReceived(peerReport(peerReq, listOf(FixAnswer(Neutral.NOTIFICATIONS, "os.listener", FixAnswer.Answer.DECLINED, sentRequestNonce() + 5))).toPacket())
        assertEquals(AskBook.State.WAITING, plugin.fixState(Neutral.NOTIFICATIONS, "os.listener"))
    }

    @Test
    fun aStarFeatureAnswerSurvivesTheWire() {
        val a = FixAnswer("*", "privacy.settings", FixAnswer.Answer.UNSUPPORTED, 5)
        assertEquals(listOf(a), FixAnswer.parse(FixAnswer.toJson(listOf(a))))
        assertTrue("n is required", FixAnswer.parse(org.json.JSONArray().put(org.json.JSONObject().put("f", "*").put("id", "x").put("a", "declined"))).isEmpty())
    }

    companion object {
        private const val DESK = "desk-fix"
    }
}
