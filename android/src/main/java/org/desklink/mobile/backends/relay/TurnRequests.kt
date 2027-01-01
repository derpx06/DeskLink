package org.desklink.mobile.backends.relay

import org.desklink.mobile.webrtc.IceServerSpec
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.BlockingQueue

/**
 * One peer's TURN questions to the relay. The relay is asked as soon as its link is the only one, so
 * the answer is there when the negotiation wants it. It is used once: a rebuild asks again, and so
 * hears what is true by then (the desk's `Peer::ask_turn`). Not thread-safe; the provider's lock guards it.
 */
internal class TurnRequests {
    private val waiters = mutableListOf<BlockingQueue<List<IceServerSpec>>>()
    private var askedAt: Long? = null
    private var ready: Pair<List<IceServerSpec>, Long>? = null

    /** Whether to send a question now: one still unanswered serves everybody. */
    fun ask(now: Long): Boolean {
        if (askedAt?.let { now - it < TIMEOUT_MS } == true) return false
        askedAt = now
        return true
    }

    /** The early answer, once, while it is fresh. */
    fun take(now: Long): List<IceServerSpec>? = ready?.takeIf { now - it.second < READY_FOR_MS }?.first.also { ready = null }

    fun await(): BlockingQueue<List<IceServerSpec>> = ArrayBlockingQueue<List<IceServerSpec>>(1).also { waiters += it }

    fun forget(waiter: BlockingQueue<List<IceServerSpec>>) {
        waiters.remove(waiter)
    }

    /** The relay's answer; empty for a refusal. */
    fun answered(servers: List<IceServerSpec>, now: Long) {
        askedAt = null
        if (waiters.isEmpty() && servers.isNotEmpty()) ready = servers to now
        waiters.forEach { it.offer(servers) }
        waiters.clear()
    }

    /** The relay is gone: nobody waits, and what it said no longer counts. */
    fun reset() {
        answered(emptyList(), 0)
        ready = null
    }

    companion object {
        const val TIMEOUT_MS = 5_000L
        const val READY_FOR_MS = 60_000L
    }
}
