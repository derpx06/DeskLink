package org.desklink.mobile.backends.relay

import org.desklink.mobile.webrtc.IceServerSpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class TurnRequestsTest {
    private val servers = listOf(IceServerSpec(listOf("turn:turn.example.org:3478"), "u", "p"))

    @Test
    fun anEarlyAnswerIsUsedOnceAndOnlyWhileFresh() {
        val turn = TurnRequests()
        assertTrue(turn.ask(1_000))
        turn.answered(servers, 1_100)
        assertEquals(servers, turn.take(2_000))
        assertNull("a rebuild asks again", turn.take(2_001))
        assertTrue(turn.ask(2_002))
        turn.answered(servers, 2_100)
        assertNull("too old", turn.take(2_100 + TurnRequests.READY_FOR_MS))
    }

    @Test
    fun aNegotiationJoinsTheQuestionAlreadyAsked() {
        val turn = TurnRequests()
        assertTrue(turn.ask(1_000))
        val waiter = turn.await()
        assertFalse("not asked twice", turn.ask(1_050))
        turn.answered(servers, 1_100)
        assertEquals(servers, waiter.poll())
        assertNull("the answer was used", turn.take(1_101))
        turn.ask(2_000)
        assertTrue("an answer that never came is not waited for again", turn.ask(2_000 + TurnRequests.TIMEOUT_MS))
    }

    @Test
    fun aRefusalOrALostRelayAnswersEverybodyAndKeepsNothing() {
        val turn = TurnRequests()
        turn.ask(1_000)
        val waiter = turn.await()
        turn.answered(emptyList(), 1_100)
        assertEquals(emptyList<IceServerSpec>(), waiter.poll())
        assertNull(turn.take(1_101))
        turn.ask(1_200)
        turn.answered(servers, 1_300)
        turn.reset()
        assertNull(turn.take(1_301))
    }

    /** The desk's numbers (relay_link/client.rs), read from its source so the two cannot drift. */
    @Test
    fun theTimesAreTheDesks() {
        val source = listOf("../src/device_links/relay_link/client.rs", "src/device_links/relay_link/client.rs").map(::File).first { it.exists() }.readText()
        fun seconds(name: String) = Regex("""const $name: Duration = Duration::from_secs\((\d+)\)""").find(source)!!.groupValues[1].toLong() * 1000
        assertEquals(seconds("TURN_TIMEOUT"), TurnRequests.TIMEOUT_MS)
        assertEquals(seconds("TURN_READY_FOR"), TurnRequests.READY_FOR_MS)
    }
}
