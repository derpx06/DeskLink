/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.webrtc

import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjection
import android.util.Log
import org.desklink.mobile.transport.DisconnectReason
import org.desklink.mobile.transport.LogicalChannel
import org.desklink.mobile.transport.SessionTransport
import org.desklink.mobile.transport.TransportCallback
import org.desklink.mobile.transport.TransportError
import org.desklink.mobile.transport.TransportErrorCode
import org.desklink.mobile.transport.TransportState
import org.desklink.mobile.transport.TransportType
import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.webrtc.DataChannel
import org.webrtc.DeskLinkVideoEncoderFactories
import org.webrtc.IceCandidate
import org.webrtc.MediaConstraints
import org.webrtc.MediaStreamTrack
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RtpParameters
import org.webrtc.ScreenCapturerAndroid
import org.webrtc.SdpObserver
import org.webrtc.SessionDescription
import org.webrtc.SurfaceTextureHelper
import org.webrtc.VideoSource
import org.webrtc.VideoTrack
import org.json.JSONObject
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread

enum class WebRtcPeerHealth { CONNECTED, DISCONNECTED, FAILED, CLOSED }

/**
 * The screen track is attached up front, in both roles, so a video m-line
 * exists from the first exchange.
 *
 * This was `false`, on the reasoning that offering an idle track made "some
 * native peers negotiate a malformed, codec-less video answer", and that screen
 * media would instead be added by "the explicit screen-session negotiation
 * path". **That path was never built**, and the flag guarded the only
 * `addTrack` in the app — so the phone captured pixels into a track attached to
 * no sender and no video could ever leave it. That is the blank mirror.
 *
 * Adding media later is not a smaller change, it is a much larger one:
 * `onRenegotiationNeeded` is a no-op, a second offer for a live attempt is
 * refused, and only the deterministic initiator may offer — so a phone that
 * wanted to start sharing had no way to ask. Negotiating an idle m-line up
 * front avoids renegotiation entirely.
 *
 * Attaching in **both** roles is deliberate. As offerer this puts video in the
 * offer; as answerer it associates the track with the transceiver `webrtcbin`
 * auto-creates from the desktop's `sendrecv` offer, which previously went
 * unanswered and left the phone `recvonly`. Since the initiator is chosen by
 * device-id comparison, fixing only one role would leave roughly half of all
 * device pairs unable to mirror.
 *
 * The original concern is real but unverified against our only peer. It is
 * tested directly against `webrtcbin` rather than assumed — see the P0 gate in
 * the mirroring plan.
 */
/** Sort key for the screen codecs: H.264 (constrained baseline, non-interleaved
 * first — what every hardware encoder and desktop decoder handles), then the
 * rest in libwebrtc's order. `sortedBy` is stable, so ties keep that order. */
internal fun h264Rank(codec: org.webrtc.RtpCapabilities.CodecCapability): Int {
    if (!codec.name.equals("H264", ignoreCase = true)) return 3
    val params = codec.parameters.orEmpty()
    val nonInterleaved = params["packetization-mode"] == "1"
    val baseline = params["profile-level-id"]?.startsWith("42e0", ignoreCase = true) == true
    return when {
        nonInterleaved && baseline -> 0
        nonInterleaved -> 1
        else -> 2
    }
}

/**
 * Text stays sharp while the desktop only watches; motion matters once it drives the phone, except
 * on the LAN, where there is bandwidth for both and resolution wins (V2).
 */
internal fun screenDegradationPreference(controlled: Boolean, lan: Boolean = false): RtpParameters.DegradationPreference =
    if (controlled && !lan) RtpParameters.DegradationPreference.BALANCED
    else RtpParameters.DegradationPreference.MAINTAIN_RESOLUTION

/**
 * The frame rate the screen is sent at: the display's (60 on a 60 Hz-or-faster panel) on the LAN,
 * at most 30 elsewhere. libwebrtc's frame-rate limiter holds the capture to this.
 */
internal fun screenMaxFramerate(displayFps: Int, lan: Boolean, phoneViewer: Boolean = false): Int =
    if (lan && !phoneViewer) displayFps else minOf(displayFps, 30)

/*
 * A phone or tablet viewer ([phoneViewer]) gets its own limits: 30 fps, a 1280 long side, 1 / 4 / 8 Mbps
 * (floor / start / ceiling). Two Wi-Fi devices share one radio's airtime, so the desk's LAN numbers do not fit:
 * Xiaomi tablet -> realme 14 5G on the LAN, 2026-12-09 (c2.qti.avc.encoder, 1632x1088 at 60 fps): congestion
 * control's estimate came in at 4.2-5.1 Mbps, the encoder was held at the 4 Mbps floor, and the pacer held
 * packets 630, 1127, 1428, 944, 630 ms (screen-stats t=1.0-3.0 s): every frame was over a second late.
 */

/** Mean pacer wait (ms) of the packets sent between two stats reads; null when none were sent. */
internal fun pacerWaitMs(lastPackets: Long, lastDelaySeconds: Double, packets: Long, delaySeconds: Double): Long? =
    (packets - lastPackets).takeIf { it > 0 }?.let { Math.round((delaySeconds - lastDelaySeconds) * 1000.0 / it) }

/** The display rate a share is captured at: 60 when the panel runs at 60 Hz or more, else 30. */
internal fun phoneScreenFps(refreshHz: Float): Int = if (refreshHz >= 59f) 60 else 30

/**
 * Where congestion control starts when a share begins (it resets the estimate). The pacer sends at
 * 2.5x the estimate, so at 2.5 Mbps a 150 KB keyframe of a 1080p-class screen took ~200 ms to
 * leave the phone; on the LAN it starts at 8 Mbps (~60 ms) and probes up from there.
 */
internal fun startScreenBitrate(lan: Boolean, phoneViewer: Boolean = false): Int =
    if (lan && phoneViewer) 4_000_000 else if (lan) 8_000_000 else 2_500_000

/**
 * The screen's bitrate floor: 4 Mbps on the LAN, 300 kbps elsewhere. A phone screen is mostly still,
 * so the stream sends far less than its target; the first Wi-Fi delay spike then cut congestion
 * control to 0.85x that small acknowledged rate and the floor. Measured on the RMX5070: every share
 * opened at 300 kbps for ~6 s (a smeared 864x1920 picture, 70-160 ms per packet in the pacer), and
 * mid-share spikes fell to ~2 Mbps. The LAN carries 16 Mbps at 6 ms RTT, so 4 is far inside it.
 */
internal fun minScreenBitrate(lan: Boolean, phoneViewer: Boolean = false): Int =
    if (lan && phoneViewer) 1_000_000 else if (lan) 4_000_000 else 300_000

/**
 * The screen's bitrate ceiling: 24 Mbps on the LAN, 8 elsewhere; congestion control backs off below it.
 * Measured on the RMX5070 with the encoder held to its target: at 16 a scroll encoded at QP 17-20,
 * at 30 at QP 10-12 but the desk lost packets (its UDP receive buffer, 208 KB here) and congestion
 * control fell to the floor mid-scroll.
 */
internal fun maxScreenBitrate(lan: Boolean, viewerKbps: Int? = null, phoneViewer: Boolean = false): Int =
    if (lan && !phoneViewer) viewerLanCeilingBps(viewerKbps) else 8_000_000

/**
 * The LAN ceiling the viewing desk asked for (`request-view.maxKbps`, from the receive buffer its kernel granted):
 * 24 Mbps when absent (an older desk) and never below it, never above 40 (mirrors `lan_ceiling_kbps` on the desk).
 */
internal fun viewerLanCeilingBps(viewerKbps: Int?): Int =
    (viewerKbps ?: 24_000).coerceIn(24_000, 40_000) * 1000

/**
 * The capture long side a share starts at: 1920, but never more than [MAX_CAPTURE_PIXELS] in the frame. A phone
 * (864x1920 = 1.66 MP) is unchanged; a tablet (1281x1920 = 2.46 MP) went to c2.qti.avc at 20 Mbps and logged
 * "Dropped frame, encoder queue full" about 8 times a second, which is the viewer's lag (Xiaomi Pad 7, 2026-11-24).
 */
internal fun startCaptureLongSide(width: Int, height: Int, phoneViewer: Boolean = false): Int {
    val long = maxOf(width, height, 1)
    val short = minOf(width, height).coerceAtLeast(1)
    val bySize = Math.sqrt(MAX_CAPTURE_PIXELS.toDouble() * long / short).toInt()
    val most = if (phoneViewer) PHONE_VIEWER_LONG_SIDE else CAPTURE_LONG_SIDES.first()
    return minOf(most, long, maxOf(bySize, CAPTURE_LONG_SIDES.last()))
}

/** A phone or tablet viewer's capture long side (see [screenMaxFramerate]). */
internal const val PHONE_VIEWER_LONG_SIDE = 1280

internal const val MAX_CAPTURE_PIXELS = 1_800_000

/** NetEq's packet cap for audio (default 200); see the RTCConfiguration in WebRtcTransport's init. */
internal const val AUDIO_JITTER_MAX_PACKETS = 50

/** The capture long side to retry at after the encoder failed at [current]; null to give up. */
internal fun nextCaptureLongSide(current: Int): Int? = CAPTURE_LONG_SIDES.firstOrNull { it < current }

internal val CAPTURE_LONG_SIDES = listOf(1920, 1280, 960, 720)

internal object WebRtcMediaNegotiationPolicy {
    const val includeScreenTrackInInitialOffer = true
}

/** State of one local SDP offer operation. A peer must never have two offers
 * in flight: native WebRTC callbacks are asynchronous and a second offer can
 * leave the signaling state stuck without producing an error. */
internal enum class OfferOperationState {
    IDLE,
    CREATING,
    SETTING_LOCAL_DESCRIPTION,
    COMPLETED,
    FAILED,
}

/** Small, testable gate used by the native SDP callbacks. */
internal class OfferOperationGate {
    private val stateRef = AtomicReference(OfferOperationState.IDLE)

    fun begin(): Boolean = stateRef.compareAndSet(
        OfferOperationState.IDLE,
        OfferOperationState.CREATING,
    )

    fun beginSettingLocalDescription(): Boolean = stateRef.compareAndSet(
        OfferOperationState.CREATING,
        OfferOperationState.SETTING_LOCAL_DESCRIPTION,
    )

    fun complete(): Boolean = stateRef.compareAndSet(
        OfferOperationState.SETTING_LOCAL_DESCRIPTION,
        OfferOperationState.COMPLETED,
    )

    fun fail(): Boolean {
        while (true) {
            val current = stateRef.get()
            when (current) {
                OfferOperationState.CREATING,
                OfferOperationState.SETTING_LOCAL_DESCRIPTION ->
                    if (stateRef.compareAndSet(current, OfferOperationState.FAILED)) return true

                OfferOperationState.IDLE,
                OfferOperationState.COMPLETED,
                OfferOperationState.FAILED -> return false
            }
        }
    }

    fun state(): OfferOperationState = stateRef.get()
}

/** One authenticated WebRTC peer connection for one DeskLink device session. */
class WebRtcTransport(
    private val context: Context,
    private val factory: PeerConnectionFactory,
    override val transportId: String,
    private val wireBinding: WebRtcWireBinding,
    iceServers: List<PeerConnection.IceServer> = emptyList(),
    private val createLocalChannels: Boolean = false,
    /** Debug "Force TURN": gather relay candidates only. */
    relayOnly: Boolean = false,
    /**
     * A LAN link to the desk exists: skip cellular adapters (libwebrtc's LOW_COST policy), so ICE
     * does not spend checks on mobile data. Decided per peer, so each rebuild looks again.
     */
    lowCostOnly: Boolean = false,
    private val observer: Observer,
) : SessionTransport {
    interface Observer {
        fun onSignalingNeeded(type: SignalingMessageType, payload: JSONObject)
        fun onEnvelope(envelope: WebRtcEnvelope)

        /**
         * A message of the liveness channel (heartbeats only). Handled where it arrives, never queued
         * behind other callbacks, so a slow feature handler cannot make a healthy desk look dead.
         */
        fun onLivenessEnvelope(envelope: WebRtcEnvelope) = onEnvelope(envelope)
        fun onControlChannelOpen()

        /** A channel feature-ready waits for ([requiredChannelsOpen]) opened. */
        fun onRequiredChannelOpen() {}
        fun onRemoteVideoTrack(track: VideoTrack)
        /** MediaProjection revocation is a screen-session event, not a peer
         * failure. The authenticated WebRTC connection stays alive so the
         * user can explicitly resume sharing after unlock or renewed consent. */
        fun onScreenCaptureStopped(reason: String)
        fun onConnectionStateChanged(state: WebRtcPeerHealth)
        fun onFailure(error: Throwable)

        /** A binary frame of the file channel, on libwebrtc's thread: queue it, do no work here. */
        fun onFileFrame(frame: ByteArray) {}

        /** The file channel's buffered amount fell: the sender may have room again. */
        fun onFileBufferedLow() {}
    }

    private val stateRef = AtomicReference(TransportState.CONNECTING)
    private val handoverRef = AtomicReference(WebRtcHandoverState.NEGOTIATING)
    private val offerOperation = OfferOperationGate()
    private val channels = ConcurrentHashMap<String, DataChannel>()
    private val peer: PeerConnection
    private val videoSource: VideoSource = factory.createVideoSource(true).also {
        it.setIsScreencast(true)
    }
    private val videoTrack: VideoTrack = factory.createVideoTrack("desklink-screen", videoSource)
    /** F1: the one audio track, in every negotiation from the first; silent until a session starts. */
    private val audioSource: org.webrtc.AudioSource = factory.createAudioSource(MediaConstraints())
    private val audioTrack: org.webrtc.AudioTrack = factory.createAudioTrack("desklink-audio", audioSource)
    private var screenCapturer: ScreenCapturerAndroid? = null
    private var screenTextureHelper: SurfaceTextureHelper? = null
    private var nextScreenCaptureEpoch = 0L
    private var activeScreenCaptureEpoch: Long? = null
    private var suppressedStopEpoch: Long? = null
    @Volatile private var screenControlled = false
    private var captureWidth = 0
    private var captureHeight = 0
    private var captureFps = 0
    /** Long side of the running capture, 0 when none; lowered on encoder failure. */
    private val captureLongSide = AtomicInteger(0)
    /** Re-delivers the last captured frame once motion stops (V2). */
    private var refinement: StaticRefinement? = null
    /** Between the running capture and [videoSource], so the capture can outlive this peer ([detachScreenCapture]). */
    private var captureSink: CaptureSink? = null
    @Volatile private var encoderGaveUp = false
    private val encoderFailureListener =
        DeskLinkVideoEncoderFactories.FailureListener { width, height -> onEncoderFailure(width, height) }

    init {
        val configuration = PeerConnection.RTCConfiguration(iceServers).apply {
            sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
            continualGatheringPolicy = PeerConnection.ContinualGatheringPolicy.GATHER_CONTINUALLY
            // Must match the desktop, which sets webrtcbin's bundle-policy to
            // max-bundle. libwebrtc defaults to BALANCED, so a data channel plus
            // a video m-line negotiated two ICE components and two DTLS
            // handshakes instead of one — slower to connect and one more thing
            // that can fail on a hostile network.
            bundlePolicy = PeerConnection.BundlePolicy.MAXBUNDLE
            // NetEq: 200 packets (4 s) lets a Wi-Fi burst grow the buffer; 50 (1 s at 20 ms, 0.5 s at
            // 10 ms) is far above any real jitter yet bounds the worst case. Min delay is already 0 (no such field in this AAR). Fast accelerate drains
            // an overgrown buffer quickly instead of at normal-rate speed-up.
            audioJitterBufferMaxPackets = AUDIO_JITTER_MAX_PACKETS
            audioJitterBufferFastAccelerate = true
            if (relayOnly) iceTransportsType = PeerConnection.IceTransportsType.RELAY
            if (lowCostOnly && !relayOnly) candidateNetworkPolicy = PeerConnection.CandidateNetworkPolicy.LOW_COST
        }
        peer = factory.createPeerConnection(configuration, PeerObserver())
            ?: error("Unable to create DeskLink WebRTC peer connection")
        if (createLocalChannels) {
            WebRtcChannel.entries.forEach { channel ->
                val init = DataChannel.Init().apply {
                    ordered = channel.ordered
                    maxRetransmits = channel.maxRetransmits ?: -1
                }
                peer.createDataChannel(channel.label, init)?.also { installChannel(it) }
            }
        }
        if (WebRtcMediaNegotiationPolicy.includeScreenTrackInInitialOffer) {
            val sender = peer.addTrack(videoTrack, listOf("desklink-screen"))
            preferHardwareH264(sender)
        }
        // F1 (A1): one sendrecv Opus section after the video, in both roles, so it is in the first
        // (signed, never renegotiated) offer/answer. An offer without audio leaves it unused.
        // Nothing records or plays until an audio session asks: no microphone, no indicator.
        peer.setAudioRecording(false)
        peer.setAudioPlayout(false)
        peer.addTrack(audioTrack, listOf("desklink-audio"))
    }

    /**
     * Puts H.264 first when this phone can **encode** it. libwebrtc offers its
     * software codecs first, so the screen went out as software VP8 even on
     * phones with a hardware H.264 encoder — and hardware VP8 is rare (a
     * Snapdragon 6-series has none). On Android 10+ libwebrtc only offers
     * H.264 for sending when `MediaCodecInfo.isHardwareAccelerated()`, so a
     * phone without one keeps its current order and stays on VP8. Receive
     * capabilities are what `setCodecPreferences` accepts; VP8 stays in the
     * list because the desktop sends VP8.
     */
    private fun preferHardwareH264(sender: org.webrtc.RtpSender?) {
        sender ?: return
        runCatching {
            val canEncodeH264 = factory
                .getRtpSenderCapabilities(MediaStreamTrack.MediaType.MEDIA_TYPE_VIDEO)
                .codecs.any { it.name.equals("H264", ignoreCase = true) }
            if (!canEncodeH264) return
            val transceiver = peer.transceivers.firstOrNull { it.sender.id() == sender.id() } ?: return
            val codecs = factory
                .getRtpReceiverCapabilities(MediaStreamTrack.MediaType.MEDIA_TYPE_VIDEO)
                .codecs
            transceiver.setCodecPreferences(codecs.sortedBy { h264Rank(it) })
        }.onFailure { Log.w(TAG, "Could not prefer H.264 for the screen", it) }
    }

    override val transportType: TransportType = TransportType.WEBRTC
    override val state: TransportState get() = stateRef.get()

    /** The `events` channel holds messages above its high-water mark and resumes under the low one. */
    private val eventsSender = FlowControlledSender(
        bufferedAmount = { channels[WebRtcChannel.EVENTS.label]?.bufferedAmount() ?: 0L },
        rawSend = { bytes -> channels[WebRtcChannel.EVENTS.label]?.send(DataChannel.Buffer(ByteBuffer.wrap(bytes), false)) == true },
    )

    private fun installChannel(channel: DataChannel) {
        // Refused, not thrown. This runs inside onDataChannel on libwebrtc's
        // native callback thread, where an exception takes the process down
        // rather than being reported -- so an unrecognised label from the
        // desktop must not be a `require`.
        // Read once: close() disposes the channel on another thread, and from then on label() throws.
        val label = channel.label()
        if (WebRtcChannel.fromLabel(label) == null) {
            Log.w("DeskLink/WebRTC", "Ignoring unknown data channel: $label")
            runCatching { channel.close() }
            return
        }
        channels[label] = channel
        channel.registerObserver(NeverThrows(object : DataChannel.Observer {
            override fun onBufferedAmountChange(previousAmount: Long) {
                when (label) {
                    WebRtcChannel.EVENTS.label -> eventsSender.onBufferedAmountChange()
                    WebRtcChannel.FILE_DATA.label ->
                        if (channel.bufferedAmount() <= FileV2.IN_FLIGHT_LOW) observer.onFileBufferedLow()
                }
            }
            override fun onStateChange() {
                if (channel.state() == DataChannel.State.CLOSED && label == WebRtcChannel.EVENTS.label) {
                    eventsSender.failAll("The events channel closed")
                }
                if (channel.state() == DataChannel.State.OPEN) {
                    stateRef.compareAndSet(TransportState.CONNECTING, TransportState.CONNECTED)
                    if (label == WebRtcChannel.CONTROL.label) observer.onControlChannelOpen()
                    if (label in REQUIRED_LABELS) observer.onRequiredChannelOpen()
                }
            }
            override fun onMessage(buffer: DataChannel.Buffer) {
                if (label == WebRtcChannel.FILE_DATA.label) {
                    // Raw binary frames: no envelope, no JSON. Copied once and queued; nothing else happens here.
                    val frame = ByteArray(buffer.data.remaining()).also { buffer.data.get(it) }
                    runCatching { observer.onFileFrame(frame) }.onFailure(observer::onFailure)
                    return
                }
                // Everything stays inside the runCatching. `Result.onSuccess`
                // is inline and does **not** catch, so the require and the
                // validate below used to throw straight out of onMessage into
                // libwebrtc's native callback thread -- a crash, not a
                // rejection. A stale-generation envelope arriving during a
                // peer replacement was enough to trigger it, which is exactly
                // when it is most likely to happen.
                runCatching {
                    if (label == WebRtcChannel.LIVENESS.label && buffer.data.remaining() > WebRtcChannel.MAX_LIVENESS_ENVELOPE_BYTES) {
                        Log.w("DeskLink/WebRTC", "Dropped an oversized liveness message")
                        return
                    }
                    val bytes = ByteArray(buffer.data.remaining()).also { buffer.data.get(it) }
                    val envelope = WebRtcEnvelope.fromJson(String(bytes, Charsets.UTF_8))
                    require(envelope.channel == label) {
                        "WebRTC envelope channel does not match its data channel"
                    }
                    // The payload is decoded and checked once, by whoever takes the message.
                    envelope.requireBoundTo(
                        wireBinding.peerDeviceId,
                        wireBinding.sessionId,
                        wireBinding.generation,
                    )
                    if (label == WebRtcChannel.LIVENESS.label) observer.onLivenessEnvelope(envelope)
                    else observer.onEnvelope(envelope)
                }.onFailure(observer::onFailure)
            }
        }))
    }

    override fun send(channel: LogicalChannel, payload: ByteArray, callback: TransportCallback) {
        val webRtcChannel = when (channel) {
            LogicalChannel.CONTROL -> WebRtcChannel.CONTROL
            // File bytes are binary frames sent by the file manager ([sendFileFrame]), never envelopes.
            LogicalChannel.PAYLOAD -> {
                callback.onFailure(TransportError(TransportErrorCode.UNSUPPORTED_CHANNEL, "Files travel as binary frames"))
                return
            }
            LogicalChannel.STREAM -> WebRtcChannel.EVENTS
        }
        sendEnvelope(webRtcChannel, "desklink.raw.v1", payload, System.currentTimeMillis(), callback)
    }

    override fun sendRealtime(channel: LogicalChannel, payload: ByteArray, callback: TransportCallback) {
        sendOn(WebRtcChannel.INPUT_REALTIME, payload, callback)
    }

    private fun sendOn(webRtcChannel: WebRtcChannel, payload: ByteArray, callback: TransportCallback) {
        try {
            sendOnChannel(webRtcChannel, payload, callback)
        } catch (disposed: IllegalStateException) {
            // Fetched just before close() disposed it: the link closed, which callers pause on.
            callback.onFailure(TransportError(TransportErrorCode.CLOSED, "WebRTC data channel was closed", disposed))
        }
    }

    private fun sendOnChannel(webRtcChannel: WebRtcChannel, payload: ByteArray, callback: TransportCallback) {
        val dataChannel = channels[webRtcChannel.label]
        if (dataChannel == null || dataChannel.state() != DataChannel.State.OPEN) {
            callback.onFailure(TransportError(TransportErrorCode.CLOSED, "WebRTC data channel is not open"))
            return
        }
        // Never hand the channel more than it takes: an oversized message closes the association.
        WebRtcEnvelope.wireRefusal(payload.size)?.let { reason ->
            Log.w(TAG, reason)
            callback.onFailure(TransportError(TransportErrorCode.INVALID_PACKET, reason))
            return
        }
        when (webRtcChannel) {
            WebRtcChannel.EVENTS -> eventsSender.send(payload, callback)
            WebRtcChannel.LIVENESS -> {
                // A heartbeat is idempotent and the next one supersedes it: skip, never queue.
                if (dataChannel.bufferedAmount() > WebRtcChannel.LIVENESS_MAX_BUFFERED_BYTES) {
                    callback.onFailure(TransportError(TransportErrorCode.SEND_FAILED, "The liveness channel is backed up"))
                    return
                }
                writeNow(dataChannel, payload, callback)
            }
            else -> writeNow(dataChannel, payload, callback)
        }
    }

    private fun writeNow(dataChannel: DataChannel, payload: ByteArray, callback: TransportCallback) {
        if (!dataChannel.send(DataChannel.Buffer(ByteBuffer.wrap(payload), false))) {
            callback.onFailure(TransportError(TransportErrorCode.SEND_FAILED, "WebRTC data channel rejected message"))
            return
        }
        callback.onSuccess()
    }

    fun sendEnvelope(
        channel: WebRtcChannel,
        messageType: String,
        payload: ByteArray,
        timestamp: Long,
        callback: TransportCallback,
    ) {
        val encoded = WebRtcEnvelope.create(
            wireBinding.senderDeviceId,
            wireBinding.sessionId,
            wireBinding.generation,
            channel,
            messageType,
            payload,
            timestamp,
        ).toJson().toString().toByteArray(Charsets.UTF_8)
        sendOn(channel, encoded, callback)
    }

    /** One binary frame of the file channel; throws a CLOSED `TransportError` when the channel is not open. */
    fun sendFileFrame(frame: ByteArray) {
        val dataChannel = channels[WebRtcChannel.FILE_DATA.label]
        // A channel close() disposed under us throws IllegalStateException: that is a closed link too, so the
        // transfer pauses at its last verified block instead of failing.
        val sent = try {
            if (dataChannel == null || dataChannel.state() != DataChannel.State.OPEN) null
            else dataChannel.send(DataChannel.Buffer(ByteBuffer.wrap(frame), true))
        } catch (disposed: IllegalStateException) {
            throw TransportError(TransportErrorCode.CLOSED, "WebRTC file channel was closed", disposed)
        }
        if (sent == null) throw TransportError(TransportErrorCode.CLOSED, "WebRTC file channel is not open")
        if (!sent) throw TransportError(TransportErrorCode.SEND_FAILED, "WebRTC file channel rejected a frame")
    }

    /** Bytes queued on the file channel: the sender's window is driven by this. A disposed channel has nothing queued. */
    fun fileBufferedAmount(): Long =
        runCatching { channels[WebRtcChannel.FILE_DATA.label]?.bufferedAmount() }.getOrNull() ?: 0L

    /**
     * Control, events and liveness are all open: what this side's feature-ready waits for, as the
     * desk's does (`required_channels_open`). A feature or a probe sent before is lost.
     */
    fun requiredChannelsOpen(): Boolean {
        // An older desk has no liveness channel (the same test as livenessChannelUsable: it takes
        // part in delta resync only if it has one); waiting for it would never send feature-ready.
        val liveness = WebRtcFeatureProfile.peerAccepts(wireBinding.peerDeviceId, DeskLinkProtocol.PACKET_TYPE_SYNC_HAVE)
        return requiredLabelsFor(liveness).all { channels[it]?.state() == DataChannel.State.OPEN }
    }

    fun isReadyForPackets(): Boolean =
        state == TransportState.CONNECTED &&
            handoverRef.get().featuresAllowed &&
            channels[WebRtcChannel.CONTROL.label]?.state() == DataChannel.State.OPEN

    fun advanceHandover(message: WebRtcHandoverMessage): WebRtcHandoverState {
        while (true) {
            val current = handoverRef.get()
            val next = current.receive(message)
            require(next != WebRtcHandoverState.FAILED || message == WebRtcHandoverMessage.CLOSE) {
                "Invalid DeskLink WebRTC handover transition: $current -> $message"
            }
            if (handoverRef.compareAndSet(current, next)) return next
        }
    }

    fun handoverState(): WebRtcHandoverState = handoverRef.get()

    /**
     * The liveness channel carries heartbeats only when it is open and the desk is a build that
     * reads it (one that takes part in delta resync): an older desk ignores an unknown channel, and
     * would hear no heartbeat at all.
     */
    private fun livenessChannelUsable(): Boolean =
        channels[WebRtcChannel.LIVENESS.label]?.state() == DataChannel.State.OPEN &&
            WebRtcFeatureProfile.peerAccepts(wireBinding.peerDeviceId, DeskLinkProtocol.PACKET_TYPE_SYNC_HAVE)

    fun sendPacket(packet: NetworkPacket, callback: TransportCallback) {
        if (!handoverRef.get().featuresAllowed) {
            callback.onFailure(
                TransportError(
                    TransportErrorCode.CLOSED,
                    "DeskLink WebRTC feature handover is incomplete",
                ),
            )
            return
        }
        // A heartbeat goes on the liveness channel; a peer without one (a mixed build) gets it on `events`.
        var target = WebRtcPacketBridge.channelFor(packet)
        if (target == WebRtcChannel.LIVENESS && !livenessChannelUsable()) target = WebRtcChannel.EVENTS
        val envelope = try {
            WebRtcPacketBridge.encode(wireBinding, packet, System.currentTimeMillis(), target)
        } catch (error: Throwable) {
            callback.onFailure(TransportError(TransportErrorCode.INVALID_PACKET, error.message ?: "Invalid WebRTC packet", error))
            return
        }
        sendOn(target, envelope.toJson().toString().toByteArray(Charsets.UTF_8), callback)
    }

    fun createOffer(): Boolean {
        if (!offerOperation.begin()) {
            Log.w(TAG, "Ignoring duplicate WebRTC offer request in state ${offerOperation.state()}")
            return false
        }
        Log.i(TAG, "Creating WebRTC offer")
        try {
        peer.createOffer(object : SdpObserverAdapter() {
            override fun onCreateSuccess(created: SessionDescription) {
                if (!offerOperation.beginSettingLocalDescription()) {
                    Log.w(TAG, "Ignoring stale WebRTC offer creation callback")
                    return
                }
                Log.i(TAG, "WebRTC offer created (${created.description.length} bytes); setting local description")
                val description = SessionDescription(created.type, WebRtcAudioSdp.withOpusParameters(created.description))
                peer.setLocalDescription(object : SdpObserverAdapter() {
                    override fun onSetSuccess() {
                        if (!offerOperation.complete()) {
                            Log.w(TAG, "Ignoring stale WebRTC local-description callback")
                            return
                        }
                        Log.i(TAG, "WebRTC local offer description set")
                        observer.onSignalingNeeded(
                            SignalingMessageType.OFFER,
                            JSONObject().put("sdp", description.description),
                        )
                    }

                    override fun onSetFailure(error: String) {
                        if (offerOperation.fail()) {
                            Log.e(TAG, "Could not set local WebRTC offer: $error")
                            observer.onFailure(
                                IllegalStateException("Could not set local WebRTC offer: $error"),
                            )
                        }
                    }
                }, description)
            }
            override fun onCreateFailure(error: String) {
                if (offerOperation.fail()) {
                    Log.e(TAG, "Could not create WebRTC offer: $error")
                    observer.onFailure(
                        IllegalStateException("Could not create WebRTC offer: $error"),
                    )
                }
            }
        }, MediaConstraints())
        } catch (error: Throwable) {
            if (offerOperation.fail()) {
                Log.e(TAG, "Could not start WebRTC offer creation", error)
                observer.onFailure(error)
            }
            return false
        }
        return true
    }

    fun createAnswer() {
        peer.createAnswer(object : SdpObserverAdapter() {
            override fun onCreateSuccess(created: SessionDescription) {
                val description = SessionDescription(created.type, WebRtcAudioSdp.withOpusParameters(created.description))
                peer.setLocalDescription(object : SdpObserverAdapter() {
                    override fun onSetSuccess() {
                        observer.onSignalingNeeded(
                            SignalingMessageType.ANSWER,
                            JSONObject().put("sdp", description.description),
                        )
                    }

                    override fun onSetFailure(error: String) = observer.onFailure(
                        IllegalStateException("Could not set local WebRTC answer: $error"),
                    )
                }, description)
            }
            override fun onCreateFailure(error: String) = observer.onFailure(
                IllegalStateException("Could not create WebRTC answer: $error"),
            )
        }, MediaConstraints())
    }

    fun setRemoteDescription(
        type: SessionDescription.Type,
        sdp: String,
        onSuccess: () -> Unit = {},
    ) {
        peer.setRemoteDescription(object : SdpObserverAdapter() {
            override fun onSetSuccess() = onSuccess()
            override fun onSetFailure(error: String) = observer.onFailure(
                IllegalStateException("Could not set remote WebRTC description: $error"),
            )
        }, SessionDescription(type, sdp))
    }

    fun addIceCandidate(candidate: IceCandidate) { peer.addIceCandidate(candidate) }

    fun restartIce() = peer.restartIce()

    /**
     * Rounds a capture dimension down to a multiple of 16.
     *
     * Android MediaCodec encoders want 16-pixel alignment
     * ([bugs.webrtc.org/13089]); vendor implementations variously crash, add a
     * green stripe down the edge, or silently pad. A 1080-wide phone is the
     * common case and **1080 is not a multiple of 16** — 1080/16 = 67.5. The
     * resulting 1080 → 1072 loses 0.7% of width and is invisible, which is a
     * good trade against a device-specific encoder failure.
     *
     * Applied to both axes because rotation swaps them.
     */
    private fun align16(value: Int): Int = value and 0xF.inv()

    fun startScreenCapture(
        permissionData: Intent,
        width: Int = 1280,
        height: Int = 720,
        fps: Int = 12,
    ) {
        // A replacement capture is intentional. Do not turn its old
        // MediaProjection callback into a false "screen locked" event for the
        // new remote session.
        stopScreenCapture()
        val captureEpoch = ++nextScreenCaptureEpoch
        val sink = CaptureSink()
        sink.onProjectionStopped = { onScreenCaptureStopped(captureEpoch) }
        sink.switchTo(videoSource.capturerObserver, running = false)
        val capturer = ScreenCapturerAndroid(
            permissionData,
            object : MediaProjection.Callback() {
                override fun onStop() = sink.projectionStopped()
            },
        )
        val helper = SurfaceTextureHelper.create(
            "DeskLink-screen-capture",
            WebRtcRuntime.eglContext(context),
        )
        screenCapturer = capturer
        screenTextureHelper = helper
        captureSink = sink
        activeScreenCaptureEpoch = captureEpoch
        captureWidth = width
        captureHeight = height
        captureFps = fps.coerceIn(1, 60)
        encoderGaveUp = false
        try {
            val handler = helper.handler
            refinement = StaticRefinement(
                REFINE_AFTER_MS,
                REFINE_REPEATS,
                schedule = { task, delay -> handler.postDelayed(task, delay) },
                cancel = { task -> handler.removeCallbacks(task) },
                force = { runCatching { helper.forceFrame() } },
            )
            val observer = RefiningCapturerObserver(sink, requireNotNull(refinement))
            capturer.initialize(
                helper,
                context,
                if (org.desklink.mobile.BuildConfig.DEBUG) firstFrameLogged(observer) else observer,
            )
            val longSide = startCaptureLongSide(width, height, phoneViewer)
            captureLongSide.set(longSide)
            DeskLinkVideoEncoderFactories.setFailureListener(encoderFailureListener)
            val (w, h) = captureSize(longSide)
            capturer.startCapture(w, h, captureFps)
        } catch (error: Throwable) {
            synchronized(this) { releaseScreenCaptureLocked(stopCapture = true) }()
            throw error
        }
        configureScreenSender(captureFps)
        startScreenLinkMonitor()
        if (org.desklink.mobile.BuildConfig.DEBUG) startScreenStatsLog()
    }

    /**
     * This peer is going away but the share is not over: the running capture is handed out, sending nothing, for the next peer to
     * [adoptScreenCapture]. Null when nothing is captured. Call before [close].
     */
    internal fun detachScreenCapture(): ScreenCapture? = synchronized(this) {
        if (activeScreenCaptureEpoch == null || encoderGaveUp) return null
        val capture = ScreenCapture(
            screenCapturer ?: return null, screenTextureHelper ?: return null, refinement ?: return null, captureSink ?: return null,
            captureWidth, captureHeight, captureFps, captureLongSide.get(),
        )
        capture.sink.switchTo(null, running = false)
        releaseScreenCaptureLocked(stopCapture = false) // forgets it; the teardown it returns is not run
        capture
    }

    /** Carries on with a capture an earlier peer left, at the display's size now ([width] x [height]). */
    internal fun adoptScreenCapture(capture: ScreenCapture, width: Int, height: Int) {
        stopScreenCapture()
        synchronized(this) {
            val captureEpoch = ++nextScreenCaptureEpoch
            capture.sink.onProjectionStopped = { onScreenCaptureStopped(captureEpoch) }
            check(!capture.sink.dead) { "Android ended the screen capture" }
            screenCapturer = capture.capturer
            screenTextureHelper = capture.helper
            refinement = capture.refinement
            captureSink = capture.sink
            activeScreenCaptureEpoch = captureEpoch
            captureWidth = capture.width
            captureHeight = capture.height
            captureFps = capture.fps
            captureLongSide.set(capture.longSide)
            encoderGaveUp = false
            DeskLinkVideoEncoderFactories.setFailureListener(encoderFailureListener)
        }
        capture.sink.switchTo(videoSource.capturerObserver, running = true)
        configureScreenSender(captureFps)
        startScreenLinkMonitor()
        if (org.desklink.mobile.BuildConfig.DEBUG) startScreenStatsLog()
        resizeScreenCapture(width, height)
        // A still screen gives no new frame by itself: the last one again, or the computer shows nothing until something moves.
        runCatching { capture.helper.forceFrame() }
    }

    /** Debug builds: when the share's first frame left the capture, after the capture was asked for. */
    private fun firstFrameLogged(target: org.webrtc.CapturerObserver): org.webrtc.CapturerObserver {
        val asked = android.os.SystemClock.elapsedRealtime()
        val first = java.util.concurrent.atomic.AtomicBoolean(true)
        Log.i(TAG, "screen-start capture asked at unix ${System.currentTimeMillis()}")
        return object : org.webrtc.CapturerObserver by target {
            override fun onFrameCaptured(frame: org.webrtc.VideoFrame) {
                if (first.getAndSet(false)) {
                    Log.i(TAG, "screen-start first frame captured +${android.os.SystemClock.elapsedRealtime() - asked} ms at unix ${System.currentTimeMillis()}")
                }
                target.onFrameCaptured(frame)
            }
        }
    }

    /**
     * The phone was rotated (or its display changed size) while it is shared: the capture follows, at the new shape, so the
     * picture is not a letterboxed copy of the old one. Off the caller's thread: changeCaptureFormat waits on the capture
     * thread.
     */
    fun resizeScreenCapture(width: Int, height: Int) {
        val capturer = synchronized(this) {
            if (screenCapturer == null || (width == captureWidth && height == captureHeight)) return
            captureWidth = width
            captureHeight = height
            screenCapturer
        } ?: return
        val longSide = captureLongSide.get().takeIf { it > 0 } ?: return
        thread(name = "DeskLink-capture-resize") {
            val (w, h) = captureSize(longSide)
            runCatching { capturer.changeCaptureFormat(w, h, captureFps) }
                .onFailure { Log.w(TAG, "Could not resize the screen capture (${it.javaClass.simpleName})") }
        }
    }

    /**
     * Scale proportionally so the long side is at most [longSide]. Clamping
     * each side separately squashed a tall phone (2400 → 1920 high, width
     * untouched), and encoding the full panel cost twice the bandwidth and
     * encoder time for no gain on a desktop window.
     */
    private fun captureSize(longSide: Int): Pair<Int, Int> {
        val scale = minOf(1.0, longSide.toDouble() / maxOf(captureWidth, captureHeight, 1))
        return align16((captureWidth * scale).toInt().coerceAtLeast(240)) to
            align16((captureHeight * scale).toInt().coerceAtLeast(240))
    }

    /**
     * Encoder thread. A hardware encoder that fails (often a size it will not
     * take) gets the capture one step smaller (1280 → 960 → 720 long side)
     * before we give up. Failures for frames larger than the current capture
     * are stale ones from before the last step, so a burst steps only once.
     */
    private fun onEncoderFailure(width: Int, height: Int) {
        val current = captureLongSide.get()
        if (current == 0 || maxOf(width, height) > current) return
        val next = nextCaptureLongSide(current)
        if (next == null) {
            if (!encoderGaveUp) {
                encoderGaveUp = true
                Log.e(TAG, "Screen encoder failed at ${width}x$height, the smallest capture size; giving up")
                // A share that says "on" and sends nothing is never left: it ends, the person is told why and the
                // computer is told it ended (the same path as a revoked capture). Off the encoder thread and outside
                // this monitor, as the retry below.
                thread(name = "DeskLink-encoder-gaveup") {
                    val live = synchronized(this) { activeScreenCaptureEpoch != null }
                    if (live) {
                        stopScreenCapture()
                        observer.onScreenCaptureStopped("This phone's video encoder failed at every size. Try sharing again")
                    }
                }
            }
            return
        }
        if (!captureLongSide.compareAndSet(current, next)) return
        Log.w(TAG, "Screen encoder failed at ${width}x$height; retrying with the capture's long side at $next")
        // Off the encoder thread, and without this monitor: changeCaptureFormat
        // waits on the capture thread, which takes the monitor in onStop. A
        // capturer disposed meanwhile throws, which is caught.
        thread(name = "DeskLink-encoder-retry") {
            val capturer = synchronized(this) { screenCapturer } ?: return@thread
            if (captureLongSide.get() != next) return@thread
            val (w, h) = captureSize(next)
            runCatching { capturer.changeCaptureFormat(w, h, captureFps) }
                .onFailure { Log.w(TAG, "Could not shrink the screen capture", it) }
        }
    }

    /**
     * Whether the desktop is controlling (not just viewing) the phone's
     * screen. Switches the live sender's degradation preference.
     */
    @Synchronized
    fun setScreenControlled(controlled: Boolean) {
        if (screenControlled == controlled) return
        screenControlled = controlled
        if (activeScreenCaptureEpoch == null) return
        updateScreenSender { it.degradationPreference = screenDegradationPreference(controlled, onLan) }
        Log.i(TAG, "Screen degradation preference: ${screenDegradationPreference(controlled, onLan)}")
    }

    /**
     * Selected candidate pair, RTT and outgoing bandwidth estimate, for a
     * connection chip; cheap enough to poll every couple of seconds.
     * [bootstrapViaRelay]: this device was reached through the relay link.
     */
    fun requestConnectionStats(bootstrapViaRelay: Boolean, callback: WebRtcConnectionStatsCallback) {
        if (state == TransportState.CLOSING || state == TransportState.CLOSED) {
            callback.onStats(null)
            return
        }
        val asked = peerGate.ifOpen { runCatching {
            peer.getStats { report ->
                // libwebrtc's signalling thread: never take this transport's monitor here. The
                // monitor is held across proxy calls that wait on this very thread (senders,
                // parameters, setBitrate), so doing so could hang every peer in the process.
                val stats = connectionStatsFrom(report.statsMap, bootstrapViaRelay)
                stats?.let { s ->
                    val lan = s.path == WebRtcConnectionPath.LAN
                    if (lan != onLan) runCatching { pathExecutor.execute { onPath(lan) } }
                }
                callback.onStats(stats)
            }
        } }
        if (asked == null || asked.isFailure) callback.onStats(null)
    }

    /**
     * The desktop's screen track on this peer, as libwebrtc announced it.
     *
     * Kept from `onAddTrack` rather than fetched with `peer.transceivers`:
     * every `getTransceivers()` call disposes the wrappers the previous call
     * returned, and disposing a `VideoTrack` wrapper detaches all its
     * renderers — a picture that decodes and is never drawn.
     */
    @Volatile
    private var announcedRemoteTrack: org.webrtc.VideoTrack? = null

    fun remoteVideoTrack(): org.webrtc.VideoTrack? = announcedRemoteTrack

    // ---- F1 audio --------------------------------------------------------------------------------

    @Volatile private var remoteAudioTrack: org.webrtc.AudioTrack? = null
    @Volatile private var playoutGain = 1.0

    @Volatile private var audioSessionStarted = false

    /** The desk's sound plays here (USAGE_MEDIA, Android's current route) only while on. */
    fun setAudioPlayout(on: Boolean) {
        if (on) audioSessionStarted = true
        peer.setAudioPlayout(on)
    }

    /** This phone's audio track carries sound (microphone or phone sound) only while on. */
    fun setAudioRecording(on: Boolean) {
        if (on) audioSessionStarted = true
        peer.setAudioRecording(on)
    }

    /**
     * Changes what the audio module records from, then records. The module chooses microphone or
     * stand-in at initialisation, and libwebrtc may already have initialised it (with no microphone)
     * during negotiation: starting it after only flipping the switch hit WebRtcAudioRecord's
     * "no AudioRecord" assertion and aborted the process. So recording is first brought fully
     * down (an on→off edge stops and uninitialises it), the source changed, then started fresh.
     * setAudioRecording blocks on the worker thread, so the three steps happen in this order.
     */
    @Synchronized
    fun restartRecording(change: () -> Unit) {
        audioSessionStarted = true
        peer.setAudioRecording(true)
        peer.setAudioRecording(false)
        change()
        peer.setAudioRecording(true)
    }

    /** 0..100 % of the desk's sound. */
    fun setPlayoutVolume(percent: Int) {
        playoutGain = percent.coerceIn(0, 100) / 100.0
        remoteAudioTrack?.setVolume(playoutGain)
    }

    /** The running screen share's projection, which phone-sound capture may reuse (no second consent). */
    @Synchronized
    fun screenProjection(): android.media.projection.MediaProjection? = screenCapturer?.mediaProjection

    /** This phone's screen is being captured for the desk right now. */
    fun isCapturingScreen(): Boolean = synchronized(this) { screenCapturer != null && activeScreenCaptureEpoch != null }

    private var screenStatsTimer: java.util.Timer? = null
    private var inboundStatsTimer: java.util.Timer? = null
    private val debugFramesAtTrack = java.util.concurrent.atomic.AtomicLong()

    /** Debug builds: the desktop's screen as this phone receives it, every
     * 2 s while pictures arrive (it starts with the first decoded frame and ends when they stop). */
    /** Started by the first decoded frame, ended by two polls with none: nothing polls `getStats` while no picture arrives. */
    @Synchronized
    private fun ensureInboundStatsLog() {
        if (inboundStatsTimer == null && stateRef.get() != TransportState.CLOSING && stateRef.get() != TransportState.CLOSED) startInboundStatsLog()
    }

    private fun startInboundStatsLog() {
        var lastPackets = -1L
        var lastFrames = -1L
        var quiet = 0
        var previous: Map<String, Any?> = emptyMap()
        var previousSound: Map<String, Any?> = emptyMap()
        inboundStatsTimer = java.util.Timer("DeskLink-inbound-stats", true).apply {
            schedule(object : java.util.TimerTask() {
                override fun run() {
                    val frames = debugFramesAtTrack.get()
                    quiet = if (frames == lastFrames) quiet + 1 else 0
                    lastFrames = frames
                    if (quiet >= 2) {
                        synchronized(this@WebRtcTransport) { inboundStatsTimer?.cancel(); inboundStatsTimer = null }
                        return
                    }
                    peerGate.ifOpen { runCatching {
                        peer.getStats { report ->
                            val inbound = report.statsMap.values.firstOrNull {
                                it.type == "inbound-rtp" && it.members["kind"] == "video"
                            } ?: return@getStats
                            val m = inbound.members
                            val packets = (m["packetsReceived"] as? Number)?.toLong() ?: 0L
                            if (packets == lastPackets) return@getStats
                            lastPackets = packets
                            val codec = (m["codecId"] as? String)?.let { report.statsMap[it]?.members?.get("mimeType") }
                            Log.i(TAG, "inbound-stats codec=$codec " + inboundStatsLine(previous, m) + " framesAtTrack=${debugFramesAtTrack.get()}")
                            report.statsMap.values.firstOrNull { it.type == "inbound-rtp" && it.members["kind"] == "audio" }?.members?.let {
                                Log.i(TAG, "inbound-stats sound " + inboundStatsLine(previousSound, it))
                                previousSound = HashMap(it)
                            }
                            previous = HashMap(m)
                        }
                    } }
                }
            }, 2_000, 2_000)
        }
    }

    private var screenLinkTimer: java.util.Timer? = null

    /** Once a second during a share: the round trip steps a weak link's floor and frame rate down and back up. */
    private fun startScreenLinkMonitor() {
        screenLinkTimer?.cancel()
        // Only this timer's (and libwebrtc's stats callback's, one at a time) use of the last pacer totals.
        var lastPackets = -1L
        var lastDelay = 0.0
        screenLinkTimer = java.util.Timer("DeskLink-screen-link", true).apply {
            schedule(object : java.util.TimerTask() {
                override fun run() {
                    peerGate.ifOpen { runCatching {
                        peer.getStats { report ->
                            val pair = report.statsMap.values.firstOrNull {
                                it.type == "candidate-pair" && it.members["nominated"] == true && it.members["state"] == "succeeded"
                            }?.members
                            val rttMs = (pair?.get("currentRoundTripTime") as? Number)?.toDouble()?.times(1000) ?: return@getStats
                            // The pacer's queue: invisible to the round trip, which only times the network (ScreenLinkMonitor).
                            val out = report.statsMap.values.firstOrNull { it.type == "outbound-rtp" && it.members["kind"] == "video" }?.members
                            val packets = (out?.get("packetsSent") as? Number)?.toLong()
                            val delay = (out?.get("totalPacketSendDelay") as? Number)?.toDouble()
                            val pacerMs = if (packets != null && delay != null && lastPackets >= 0) pacerWaitMs(lastPackets, lastDelay, packets, delay) else null
                            if (packets != null && delay != null) { lastPackets = packets; lastDelay = delay }
                            if (linkMonitor.onRoundTrip(rttMs, pacerMs)) runCatching { pathExecutor.execute { applyScreenLimitsIfSharing() } }
                        }
                    } }
                }
            }, 1_000, 1_000)
        }
    }

    @Synchronized
    private fun applyScreenLimitsIfSharing() {
        if (activeScreenCaptureEpoch != null) applyScreenLimits(captureFps)
    }

    /** Debug builds: a line every 500 ms for a share's first 3 s, then the timer stops, of what the screen
     * sender is doing — the only way to see why libwebrtc holds frames back on a real network. */
    private fun startScreenStatsLog() {
        screenStatsTimer?.cancel()
        var lastPackets = 0L
        var lastDelay = 0.0
        var lastBytes = 0L
        var lastQp = 0L
        var lastEncoded = 0L
        var lastAt = android.os.SystemClock.elapsedRealtime()
        var tick = 0
        screenStatsTimer = java.util.Timer("DeskLink-screen-stats", true).apply {
            schedule(object : java.util.TimerTask() {
                override fun run() {
                    // Every 500 ms for the first 3 s of a share (its start is what lags), then the timer ends:
                    // no getStats polling for the rest of the share. Only this timer's thread touches tick and the last* values.
                    tick++
                    if (tick > 6) { screenStatsTimer?.cancel(); return }
                    peerGate.ifOpen { runCatching {
                        peer.getStats { report ->
                            val out = report.statsMap.values.firstOrNull {
                                it.type == "outbound-rtp" && it.members["kind"] == "video"
                            }?.members ?: return@getStats
                            val pair = report.statsMap.values.firstOrNull {
                                it.type == "candidate-pair" && it.members["nominated"] == true &&
                                    it.members["state"] == "succeeded"
                            }?.members
                            val source = report.statsMap.values.firstOrNull {
                                it.type == "media-source" && it.members["kind"] == "video"
                            }?.members
                            val packets = (out["packetsSent"] as? Number)?.toLong() ?: 0L
                            val delay = (out["totalPacketSendDelay"] as? Number)?.toDouble() ?: 0.0
                            // Mean time a packet of the last 2 s waited in the pacer: the phone's share of the lag.
                            val pacerMs = pacerWaitMs(lastPackets, lastDelay, packets, delay)
                            lastPackets = packets
                            lastDelay = delay
                            val bytes = (out["bytesSent"] as? Number)?.toLong() ?: 0L
                            val qpSum = (out["qpSum"] as? Number)?.toLong() ?: 0L
                            val encoded = (out["framesEncoded"] as? Number)?.toLong() ?: 0L
                            // Sent rate and mean QP since the last line: what reached the wire and how coarse it was.
                            val now = android.os.SystemClock.elapsedRealtime()
                            val sentKbps = (bytes - lastBytes) * 8 / maxOf(1L, now - lastAt)
                            lastAt = now
                            val qp = (qpSum - lastQp).takeIf { encoded > lastEncoded }?.div(encoded - lastEncoded)
                            lastBytes = bytes
                            lastQp = qpSum
                            lastEncoded = encoded
                            Log.i(
                                TAG,
                                "screen-stats t=${tick * 500}ms pacerMs=$pacerMs sentKbps=$sentKbps qp=$qp encoder=${out["encoderImplementation"]} " +
                                    "srcFps=${source?.get("framesPerSecond")} encFps=${out["framesPerSecond"]} " +
                                    "framesEncoded=${out["framesEncoded"]} framesSent=${out["framesSent"]} " +
                                    "target=${out["targetBitrate"]} availOut=${pair?.get("availableOutgoingBitrate")} " +
                                    "rtt=${pair?.get("currentRoundTripTime")} limit=${out["qualityLimitationReason"]} " +
                                    "nack=${out["nackCount"]} pli=${out["pliCount"]} fir=${out["firCount"]} " +
                                    "keyframes=${out["keyFramesEncoded"]} packets=${out["packetsSent"]} " +
                                    "retx=${out["retransmittedPacketsSent"]} " +
                                    "sendDelay=${out["totalPacketSendDelay"]} size=${out["frameWidth"]}x${out["frameHeight"]}",
                            )
                        }
                    } }
                }
            }, 500, 500)
        }
    }

    /**
     * libwebrtc otherwise starts the screen at ~300 kbps with no ceiling and
     * takes seconds to look sharp. Its congestion control still adapts inside
     * these bounds. A viewing desktop keeps text readable (drop frames before
     * resolution); a controlling one keeps motion ([setScreenControlled]).
     */
    @Synchronized
    private fun configureScreenSender(fps: Int) {
        val baseFps = screenMaxFramerate(fps, onLan, phoneViewer)
        linkMonitor.reset(minScreenBitrate(onLan, phoneViewer), baseFps)
        applyScreenLimits(fps, restart = true)
    }

    /** The link monitor's weak-link limits: the floor and frame rate a queue has stepped down to. */
    /** The viewing desk's own LAN ceiling (kbit/s), set from its `request-view`; null = the 24 Mbps default. */
    @Volatile var viewerLanCeilingKbps: Int? = null

    /** The viewer is a phone or tablet, set from its `request-view` before the capture starts: its own limits ([screenMaxFramerate]). */
    @Volatile var phoneViewer = false

    @Volatile private var linkMonitor = ScreenLinkMonitor(minScreenBitrate(false), 30)

    /** [restart] sets the start bitrate (a share's beginning); a monitor step moves the bounds only, so the estimate is not reset. */
    private fun applyScreenLimits(fps: Int, restart: Boolean = false) {
        val (min, max) = linkMonitor.floor to maxScreenBitrate(onLan, viewerLanCeilingKbps, phoneViewer)
        val start = startScreenBitrate(onLan, phoneViewer)
        peerGate.ifOpen { runCatching { peer.setBitrate(min, if (restart) maxOf(min, start) else null, max) } }
        if (org.desklink.mobile.BuildConfig.DEBUG) Log.i(TAG, "screen sender lan=$onLan phoneViewer=$phoneViewer bitrate $min/$start/$max fps=${linkMonitor.fps}")
        updateScreenSender { parameters ->
            parameters.degradationPreference = screenDegradationPreference(screenControlled, onLan)
            parameters.encodings.forEach { encoding ->
                encoding.minBitrateBps = min
                encoding.maxBitrateBps = max
                encoding.maxFramerate = linkMonitor.fps
            }
        }
    }

    /** Guards the peer calls made off libwebrtc's threads against [close]'s dispose. */
    private val peerGate = PeerGate()

    /** Whether the selected ICE pair is on the LAN, as the last stats read said. */
    @Volatile private var onLan = false

    /** Where path changes are applied: off libwebrtc's threads, one at a time, in order. */
    private val pathExecutor = org.desklink.mobile.helpers.Guarded.single("DeskLink-screen-path")

    /** The path moved on or off the LAN: a live capture takes the matching ceiling and preference. */
    @Synchronized
    private fun onPath(lan: Boolean) {
        if (lan == onLan) return
        onLan = lan
        if (activeScreenCaptureEpoch != null) configureScreenSender(captureFps)
    }

    private fun updateScreenSender(change: (RtpParameters) -> Unit) = peerGate.ifOpen {
        val sender = peer.senders.firstOrNull { it.track()?.kind() == MediaStreamTrack.VIDEO_TRACK_KIND } ?: return@ifOpen
        runCatching {
            val parameters = sender.parameters
            change(parameters)
            sender.parameters = parameters
        }.onFailure { Log.w(TAG, "Could not set screen sender parameters", it) }
    }

    /**
     * Ends a locally requested capture without reporting it as a privacy
     * revocation. The MediaProjection callback may arrive later, so it is
     * bound to the exact capture epoch and cannot pause a newer capture.
     */
    fun stopScreenCapture() {
        val release = synchronized(this) {
            val epoch = activeScreenCaptureEpoch ?: return
            suppressedStopEpoch = epoch
            releaseScreenCaptureLocked(stopCapture = true)
        }
        release()
    }

    private fun onScreenCaptureStopped(captureEpoch: Long) {
        var release: (() -> Unit)? = null
        synchronized(this) {
            when {
                suppressedStopEpoch == captureEpoch -> suppressedStopEpoch = null
                activeScreenCaptureEpoch == captureEpoch -> release = releaseScreenCaptureLocked(stopCapture = false)
            }
        }
        release?.let {
            it()
            observer.onScreenCaptureStopped(
                "Android screen capture permission was revoked or stopped",
            )
        }
    }

    /**
     * Caller holds this instance monitor, and runs the returned teardown after leaving it: stopCapture() waits for the
     * capture thread, which takes this monitor in onStop (Android's own "Stop sharing"), so tearing down inside it could
     * leave the two waiting on each other for good.
     */
    private fun releaseScreenCaptureLocked(stopCapture: Boolean): () -> Unit {
        refinement?.stop()
        refinement = null
        screenStatsTimer?.cancel()
        screenStatsTimer = null
        screenLinkTimer?.cancel()
        screenLinkTimer = null
        val capturer = screenCapturer
        val helper = screenTextureHelper
        screenCapturer = null
        screenTextureHelper = null
        captureSink = null
        activeScreenCaptureEpoch = null
        captureLongSide.set(0)
        DeskLinkVideoEncoderFactories.clearFailureListener(encoderFailureListener)
        return {
            if (stopCapture) runCatching { capturer?.stopCapture() }
            capturer?.dispose()
            helper?.dispose()
        }
    }

    override fun close(reason: DisconnectReason) {
        val previous = stateRef.getAndSet(TransportState.CLOSING)
        if (previous == TransportState.CLOSED || previous == TransportState.CLOSING) return
        // Messages held back on the events channel were never sent: say so (a Lock or a Ring goes
        // back to the offline queue), before the channels are disposed.
        eventsSender.failAll("The WebRTC session closed")
        stopScreenCapture()
        pathExecutor.shutdownNow()
        // A stats poll or path change already running finishes first; none starts after.
        peerGate.close()
        synchronized(this) { inboundStatsTimer?.cancel() }
        // The audio module is the process's one: this peer closing must not silence another computer's live session.
        if (org.desklink.mobile.plugins.audio.PhoneAudio.mayReset(org.desklink.mobile.plugins.audio.PhoneAudio.sendingTo, wireBinding.peerDeviceId)) PhoneAudioEngine.reset()
        videoTrack.dispose()
        videoSource.dispose()
        audioTrack.dispose()
        audioSource.dispose()
        channels.values.forEach(DataChannel::dispose)
        channels.clear()
        peer.close()
        peer.dispose()
        stateRef.set(TransportState.CLOSED)
    }

    private inner class PeerObserver : PeerConnection.Observer {
        override fun onSignalingChange(newState: PeerConnection.SignalingState) = Unit
        override fun onIceConnectionChange(newState: PeerConnection.IceConnectionState) {
            when (newState) {
                PeerConnection.IceConnectionState.CONNECTED,
                PeerConnection.IceConnectionState.COMPLETED -> {
                    stateRef.set(TransportState.CONNECTED)
                    observer.onConnectionStateChanged(WebRtcPeerHealth.CONNECTED)
                }
                PeerConnection.IceConnectionState.DISCONNECTED -> {
                    stateRef.set(TransportState.FAILED)
                    observer.onConnectionStateChanged(WebRtcPeerHealth.DISCONNECTED)
                }
                PeerConnection.IceConnectionState.FAILED -> {
                    stateRef.set(TransportState.FAILED)
                    observer.onConnectionStateChanged(WebRtcPeerHealth.FAILED)
                }
                PeerConnection.IceConnectionState.CLOSED ->
                    observer.onConnectionStateChanged(WebRtcPeerHealth.CLOSED)
                else -> Unit
            }
        }
        override fun onIceConnectionReceivingChange(receiving: Boolean) = Unit
        override fun onIceGatheringChange(newState: PeerConnection.IceGatheringState) {
            if (newState == PeerConnection.IceGatheringState.COMPLETE) {
                observer.onSignalingNeeded(SignalingMessageType.END_OF_CANDIDATES, JSONObject())
            }
        }
        override fun onIceCandidate(candidate: IceCandidate) {
            observer.onSignalingNeeded(SignalingMessageType.ICE_CANDIDATE, JSONObject()
                .put("sdpMid", candidate.sdpMid)
                .put("sdpMLineIndex", candidate.sdpMLineIndex)
                .put("candidate", candidate.sdp))
        }
        override fun onIceCandidatesRemoved(candidates: Array<out IceCandidate>) = Unit
        override fun onAddStream(stream: org.webrtc.MediaStream) = Unit
        override fun onRemoveStream(stream: org.webrtc.MediaStream) = Unit
        override fun onDataChannel(dataChannel: DataChannel) = installChannel(dataChannel)
        override fun onRenegotiationNeeded() = Unit
        override fun onAddTrack(receiver: org.webrtc.RtpReceiver, mediaStreams: Array<out org.webrtc.MediaStream>) {
            Log.i(TAG, "onAddTrack ${receiver.track()?.kind()} streams=${mediaStreams.size}")
            (receiver.track() as? VideoTrack)?.let(::announceRemoteTrack)
            (receiver.track() as? org.webrtc.AudioTrack)?.let(::announceRemoteAudio)
        }

        // Unified Plan's callback. The legacy onAddTrack is not reliably
        // delivered for a webrtcbin answer; without one of them the desktop's
        // picture decoded but no renderer was ever given its track.
        override fun onTrack(transceiver: org.webrtc.RtpTransceiver) {
            Log.i(TAG, "onTrack ${transceiver.mediaType} mid=${transceiver.mid}")
            (transceiver.receiver.track() as? VideoTrack)?.let(::announceRemoteTrack)
            (transceiver.receiver.track() as? org.webrtc.AudioTrack)?.let(::announceRemoteAudio)
        }

        private fun announceRemoteAudio(track: org.webrtc.AudioTrack) {
            if (remoteAudioTrack?.id() == track.id()) return
            remoteAudioTrack = track
            track.setVolume(playoutGain)
        }

        private fun announceRemoteTrack(track: VideoTrack) {
            if (announcedRemoteTrack?.id() == track.id()) return
            announcedRemoteTrack = track
            Log.i(TAG, "Remote video track ${track.id()} enabled=${track.enabled()} state=${track.state()}")
            if (org.desklink.mobile.BuildConfig.DEBUG) {
                runCatching { track.addSink { debugFramesAtTrack.incrementAndGet(); ensureInboundStatsLog() } }
            }
            observer.onRemoteVideoTrack(track)
        }
        override fun onConnectionChange(newState: PeerConnection.PeerConnectionState) {
            // Negotiation can start recording/playout despite the switches set at creation: idle
            // again once connected, until an audio session turns them on.
            if (newState == PeerConnection.PeerConnectionState.CONNECTED && !audioSessionStarted) {
                peer.setAudioRecording(false)
                peer.setAudioPlayout(false)
            }
            if (newState == PeerConnection.PeerConnectionState.FAILED) {
                stateRef.set(TransportState.FAILED)
                observer.onConnectionStateChanged(WebRtcPeerHealth.FAILED)
            }
        }
    }

    internal fun offerOperationState(): OfferOperationState = offerOperation.state()

    private open class SdpObserverAdapter : SdpObserver {
        override fun onCreateSuccess(description: SessionDescription) = Unit
        override fun onSetSuccess() = Unit
        override fun onCreateFailure(error: String) = Unit
        override fun onSetFailure(error: String) = Unit
    }

    companion object {
        private const val TAG = "DeskLink/WebRTC"
        /** How long after the last frame (and between repeats) the capture re-delivers it for refinement. */
        const val REFINE_AFTER_MS = 100L
        val REQUIRED_LABELS = WebRtcChannel.REQUIRED.map { it.label }.toSet()

        /** What feature-ready waits for: control and events, and liveness when the desk has that channel. */
        internal fun requiredLabelsFor(peerHasLiveness: Boolean): Set<String> =
            if (peerHasLiveness) REQUIRED_LABELS else REQUIRED_LABELS - WebRtcChannel.LIVENESS.label

        /** Repeats of a still picture: about half a second of refinement after every movement. */
        const val REFINE_REPEATS = 5
    }
}

/**
 * One debug line of the desk→phone video: rates over the last interval where the stats are
 * running totals (decode time per frame, jitter-buffer delay per frame), counters as they stand.
 * Pure, so the arithmetic is tested.
 */
internal fun inboundStatsLine(previous: Map<String, Any?>, current: Map<String, Any?>): String {
    fun num(map: Map<String, Any?>, key: String) = (map[key] as? Number)?.toDouble()
    fun delta(key: String) = num(current, key)?.let { it - (num(previous, key) ?: 0.0) }
    fun perFrame(total: String, count: String): String {
        val t = delta(total) ?: return "-"
        val c = delta(count)?.takeIf { it > 0 } ?: return "-"
        return "%.1f".format(t / c * 1000)
    }
    // How unevenly frames come out: the spread of the time between two, 0 for a perfectly steady picture.
    val spread = delta("framesDecoded")?.takeIf { it > 0 }?.let { n ->
        val sum = delta("totalInterFrameDelay") ?: return@let null
        val squares = delta("totalSquaredInterFrameDelay") ?: return@let null
        kotlin.math.sqrt(((squares - sum * sum / n) / n).coerceAtLeast(0.0)) * 1000
    }
    return "decoder=${current["decoderImplementation"]} fps=${num(current, "framesPerSecond")?.let { "%.0f".format(it) } ?: "-"} " +
        "decodeMs=${perFrame("totalDecodeTime", "framesDecoded")} " +
        "jitterBufferMs=${perFrame("jitterBufferDelay", "jitterBufferEmittedCount")} " +
        "spreadMs=${spread?.let { "%.1f".format(it) } ?: "-"} " +
        // What the network alone asks for, and what is aimed at with the sound's delay added.
        "networkMs=${perFrame("jitterBufferMinimumDelay", "jitterBufferEmittedCount")} " +
        "targetMs=${perFrame("jitterBufferTargetDelay", "jitterBufferEmittedCount")} " +
        "jitterMs=${num(current, "jitter")?.let { "%.1f".format(it * 1000) } ?: "-"} " +
        "freezes=${current["freezeCount"]} dropped=${current["framesDropped"]} " +
        "lost=${current["packetsLost"]} decoded=${current["framesDecoded"]} keyFrames=${current["keyFramesDecoded"]} " +
        "nack=${current["nackCount"]} pli=${current["pliCount"]} size=${current["frameWidth"]}x${current["frameHeight"]}"
}

/**
 * Calls into a PeerConnection from timer and worker threads (stats polls, path changes, sender
 * limits) against the close that disposes it: [close] waits for a call in flight and every later call
 * is skipped, so none reaches a disposed peer (a native use-after-free; a stats TimerTask that close()
 * had already cancelled could still be running). Never taken on libwebrtc's own threads: a call in
 * here may wait on them.
 */
internal class PeerGate {
    private var closed = false

    /** Runs [call] unless the peer is closed; null when it was not run. */
    @Synchronized
    fun <T> ifOpen(call: () -> T): T? = if (closed) null else call()

    /** Waits for a call in flight, then refuses every later one. */
    @Synchronized
    fun close() {
        closed = true
    }
}
