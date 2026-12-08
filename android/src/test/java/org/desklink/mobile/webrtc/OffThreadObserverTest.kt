/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.webrtc.VideoTrack
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class OffThreadObserverTest {
    private class Recorder(
        val entered: CountDownLatch = CountDownLatch(1),
        val hold: CountDownLatch? = null,
    ) : WebRtcTransport.Observer {
        val threads = CopyOnWriteArrayList<Thread>()
        val states = CopyOnWriteArrayList<WebRtcPeerHealth>()

        override fun onConnectionStateChanged(state: WebRtcPeerHealth) {
            threads += Thread.currentThread()
            states += state
            entered.countDown()
            hold?.await()
        }

        override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
        override fun onEnvelope(envelope: WebRtcEnvelope) = Unit
        override fun onControlChannelOpen() = Unit
        override fun onRemoteVideoTrack(track: VideoTrack) = Unit
        override fun onScreenCaptureStopped(reason: String) = Unit
        override fun onFailure(error: Throwable) = Unit
    }

    @Test
    fun `the required channels opening reaches the coordinator`() {
        val reached = CountDownLatch(1)
        val target = object : WebRtcTransport.Observer {
            override fun onRequiredChannelOpen() = reached.countDown()
            override fun onConnectionStateChanged(state: WebRtcPeerHealth) = Unit
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
            override fun onEnvelope(envelope: WebRtcEnvelope) = Unit
            override fun onControlChannelOpen() = Unit
            override fun onRemoteVideoTrack(track: VideoTrack) = Unit
            override fun onScreenCaptureStopped(reason: String) = Unit
            override fun onFailure(error: Throwable) = Unit
        }
        val events = DeferredTaskExecutor("test-observer-required")
        try {
            OffThreadObserver(target, events).onRequiredChannelOpen()
            assertTrue("feature-ready waits for this", reached.await(1, TimeUnit.SECONDS))
        } finally {
            events.close()
        }
    }

    /**
     * libwebrtc runs every observer callback on one signaling thread shared by
     * all peers in the process. A callback that waits on the coordinator lock
     * while another thread holds that lock across `createDataChannel` (which
     * itself waits for the signaling thread) is a deadlock that wedged the LAN
     * receive thread on the first desktop restart.
     */
    @Test
    fun `a blocked callback never holds the calling libwebrtc thread`() {
        val release = CountDownLatch(1)
        val target = Recorder(hold = release)
        val events = DeferredTaskExecutor("test-observer-events")
        val libwebrtc = Executors.newSingleThreadExecutor()
        try {
            val observer = OffThreadObserver(target, events)
            val returned = libwebrtc.submit { observer.onConnectionStateChanged(WebRtcPeerHealth.FAILED) }

            returned.get(1, TimeUnit.SECONDS)
            assertTrue("callback should still run", target.entered.await(1, TimeUnit.SECONDS))
            assertNotEquals(
                "callback must not run on the calling thread",
                Thread.currentThread(),
                target.threads.single(),
            )
        } finally {
            release.countDown()
            events.close()
            libwebrtc.shutdownNow()
        }
    }

    @Test
    fun `callbacks keep their order`() {
        val target = Recorder(entered = CountDownLatch(3))
        val events = DeferredTaskExecutor("test-observer-order")
        val observer = OffThreadObserver(target, events)

        observer.onConnectionStateChanged(WebRtcPeerHealth.CONNECTED)
        observer.onConnectionStateChanged(WebRtcPeerHealth.DISCONNECTED)
        observer.onConnectionStateChanged(WebRtcPeerHealth.FAILED)

        assertTrue(target.entered.await(1, TimeUnit.SECONDS))
        assertEquals(
            listOf(WebRtcPeerHealth.CONNECTED, WebRtcPeerHealth.DISCONNECTED, WebRtcPeerHealth.FAILED),
            target.states.toList(),
        )
        events.close()
    }

    /** A dying peer's last callbacks race the coordinator's shutdown. Throwing
     * from libwebrtc's native thread would take the process down. */
    @Test
    fun `a callback after close is dropped instead of thrown`() {
        val target = Recorder()
        val events = DeferredTaskExecutor("test-observer-closed")
        val observer = OffThreadObserver(target, events)
        events.close()

        observer.onConnectionStateChanged(WebRtcPeerHealth.CLOSED)

        assertTrue(target.states.isEmpty())
    }

    /** A heartbeat must be handled where it arrives, even while the event thread is stuck in a slow handler. */
    @Test
    fun `liveness is delivered at once even when the event thread is busy`() {
        val release = CountDownLatch(1)
        val delivered = CountDownLatch(1)
        val target = object : WebRtcTransport.Observer {
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
            override fun onEnvelope(envelope: WebRtcEnvelope) = release.await().let { }
            override fun onLivenessEnvelope(envelope: WebRtcEnvelope) = delivered.countDown()
            override fun onControlChannelOpen() = Unit
            override fun onRemoteVideoTrack(track: VideoTrack) = Unit
            override fun onScreenCaptureStopped(reason: String) = Unit
            override fun onConnectionStateChanged(state: WebRtcPeerHealth) = Unit
            override fun onFailure(error: Throwable) = Unit
        }
        val events = DeferredTaskExecutor("test-observer-liveness")
        try {
            val observer = OffThreadObserver(target, events)
            val envelope = WebRtcEnvelope.create("a", 1, 1, WebRtcChannel.LIVENESS, "desklink.packet.v1", ByteArray(1), 1)
            observer.onEnvelope(envelope) // a feature message that is stuck
            observer.onLivenessEnvelope(envelope)
            assertTrue("the heartbeat waited behind a slow handler", delivered.await(1, TimeUnit.SECONDS))
        } finally {
            release.countDown()
            events.close()
        }
    }

    /**
     * Glide's pointer rides the input channels: a notification burst stuck on the event thread used to hold every motion packet
     * behind it (the pointer lagged, then jumped). Input runs on its own thread, in its own order.
     */
    @Test
    fun `input is never queued behind a busy event thread`() {
        val release = CountDownLatch(1)
        val inputSeen = CopyOnWriteArrayList<String>()
        val inputDone = CountDownLatch(3)
        val target = object : WebRtcTransport.Observer {
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
            override fun onEnvelope(envelope: WebRtcEnvelope) {
                if (OffThreadObserver.isInput(envelope.channel)) { inputSeen += envelope.messageId; inputDone.countDown() } else release.await()
            }
            override fun onControlChannelOpen() = Unit
            override fun onRemoteVideoTrack(track: VideoTrack) = Unit
            override fun onScreenCaptureStopped(reason: String) = Unit
            override fun onConnectionStateChanged(state: WebRtcPeerHealth) = Unit
            override fun onFailure(error: Throwable) = Unit
        }
        val events = DeferredTaskExecutor("test-observer-events-busy")
        val input = DeferredTaskExecutor("test-observer-input")
        try {
            val observer = OffThreadObserver(target, events, input = input)
            observer.onEnvelope(envelope(channel = WebRtcChannel.EVENTS.label, id = "notification")) // stuck
            observer.onEnvelope(envelope(channel = WebRtcChannel.INPUT_REALTIME.label, id = "move-1"))
            observer.onEnvelope(envelope(channel = WebRtcChannel.INPUT_RELIABLE.label, id = "click"))
            observer.onEnvelope(envelope(channel = WebRtcChannel.INPUT_REALTIME.label, id = "move-2"))
            assertTrue("input waited behind the event thread", inputDone.await(1, TimeUnit.SECONDS))
            assertEquals("in the order they came", listOf("move-1", "click", "move-2"), inputSeen.toList())
        } finally {
            release.countDown()
            events.close()
            input.close()
        }
    }

    /** Envelopes refused by a closed executor must not count against the backlog bound (C2). */
    @Test
    fun `envelopes after close never trip the backlog failure`() {
        val failures = CopyOnWriteArrayList<Throwable>()
        val target = object : WebRtcTransport.Observer {
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
            override fun onEnvelope(envelope: WebRtcEnvelope) = Unit
            override fun onControlChannelOpen() = Unit
            override fun onRemoteVideoTrack(track: VideoTrack) = Unit
            override fun onScreenCaptureStopped(reason: String) = Unit
            override fun onConnectionStateChanged(state: WebRtcPeerHealth) = Unit
            override fun onFailure(error: Throwable) { failures += error }
        }
        val events = DeferredTaskExecutor("test-observer-closed-backlog")
        val observer = OffThreadObserver(target, events, maxQueuedEnvelopes = 3)
        events.close()
        repeat(20) { observer.onEnvelope(envelope()) }
        Thread.sleep(200)
        assertTrue(failures.toString(), failures.isEmpty())
    }

    private fun envelope(payload: String = "eA==", channel: String = "events", id: String = "m") = WebRtcEnvelope(
        protocolVersion = 1, messageId = id, deviceId = "d", sessionId = 1, connectionGeneration = 1, channel = channel,
        messageType = "t", timestamp = 0, flags = 0, payloadLength = 1, payloadBase64 = payload,
    )

    /** A handler that is stuck while the peer keeps sending: the backlog is bounded and the connection fails, loudly and once. */
    @Test
    fun `a backlog past its bound fails the connection once instead of growing`() {
        val release = CountDownLatch(1)
        val handled = java.util.concurrent.atomic.AtomicInteger()
        val failures = CopyOnWriteArrayList<Throwable>()
        val failed = CountDownLatch(1)
        val target = object : WebRtcTransport.Observer {
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
            override fun onEnvelope(envelope: WebRtcEnvelope) { handled.incrementAndGet(); release.await() }
            override fun onControlChannelOpen() = Unit
            override fun onRemoteVideoTrack(track: VideoTrack) = Unit
            override fun onScreenCaptureStopped(reason: String) = Unit
            override fun onConnectionStateChanged(state: WebRtcPeerHealth) = Unit
            override fun onFailure(error: Throwable) { failures += error; failed.countDown() }
        }
        val events = DeferredTaskExecutor("test-observer-backlog")
        try {
            val observer = OffThreadObserver(target, events, maxQueuedEnvelopes = 10, maxQueuedBytes = Long.MAX_VALUE)
            repeat(1000) { observer.onEnvelope(envelope()) }
            assertTrue("the connection is failed", failed.await(2, TimeUnit.SECONDS))
            release.countDown()
            val drained = CountDownLatch(1)
            events.execute { drained.countDown() } // the queue is in order: everything before this has run
            assertTrue(drained.await(2, TimeUnit.SECONDS))
            assertEquals("one failure, however many came after", 1, failures.size)
            assertTrue("no more than the bound was ever queued", handled.get() <= 10)
        } finally {
            release.countDown()
            events.close()
        }
    }

    @Test
    fun `the bytes waiting are bounded too, and a drained queue accepts again`() {
        val failures = CopyOnWriteArrayList<Throwable>()
        val seen = java.util.concurrent.atomic.AtomicInteger()
        val target = object : WebRtcTransport.Observer {
            override fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject) = Unit
            override fun onEnvelope(envelope: WebRtcEnvelope) { seen.incrementAndGet() }
            override fun onControlChannelOpen() = Unit
            override fun onRemoteVideoTrack(track: VideoTrack) = Unit
            override fun onScreenCaptureStopped(reason: String) = Unit
            override fun onConnectionStateChanged(state: WebRtcPeerHealth) = Unit
            override fun onFailure(error: Throwable) { failures += error }
        }
        val events = DeferredTaskExecutor("test-observer-bytes")
        val observer = OffThreadObserver(target, events, maxQueuedEnvelopes = 100, maxQueuedBytes = 1000)
        // Steady traffic, each handled before the next: never near the bound.
        repeat(200) {
            observer.onEnvelope(envelope("x".repeat(500)))
            val deadline = System.nanoTime() + 2_000_000_000L
            while (seen.get() <= it && System.nanoTime() < deadline) Thread.sleep(1)
        }
        assertEquals(200, seen.get())
        assertTrue(failures.isEmpty())
        events.close()
    }
}
