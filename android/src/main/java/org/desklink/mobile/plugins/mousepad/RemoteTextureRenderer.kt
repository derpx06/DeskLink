/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.mousepad

import android.content.Context
import android.graphics.SurfaceTexture
import android.view.TextureView
import org.desklink.mobile.webrtc.WebRtcRuntime
import org.webrtc.EglBase
import org.webrtc.EglRenderer
import org.webrtc.GlRectDrawer
import org.webrtc.VideoFrame
import org.webrtc.VideoSink
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * The remote desktop picture, drawn into a [TextureView] so it can be zoomed
 * and panned like any other view. libwebrtc's `SurfaceViewRenderer` cannot:
 * a SurfaceView's surface ignores view scaling. Frames stretch to the view, so
 * the caller sizes it to the picture's aspect ratio.
 */
class RemoteTextureRenderer(context: Context) : TextureView(context), TextureView.SurfaceTextureListener, VideoSink {
    private val renderer = EglRenderer("DeskLink-desktop-view")

    init {
        renderer.init(WebRtcRuntime.eglContext(context), EglBase.CONFIG_PLAIN, GlRectDrawer())
        surfaceTextureListener = this
        isOpaque = false
    }

    /** The picture's own size, as last drawn. */
    @Volatile private var picture = 0 to 0

    override fun onFrame(frame: VideoFrame) {
        val size = frame.rotatedWidth to frame.rotatedHeight
        if (size != picture) {
            picture = size
            post { surfaceTexture?.let(::keepEveryPixel) }
        }
        renderer.onFrame(frame)
    }

    /**
     * Drawn at the picture's own size, not the view's: in a narrow view it was first shrunk to that, and zooming in then
     * enlarged what was left. The view puts its own size back whenever it is laid out.
     */
    private fun keepEveryPixel(surface: SurfaceTexture) {
        val (w, h) = picture
        if (w > 0 && h > 0) surface.setDefaultBufferSize(w, h)
    }

    override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) {
        keepEveryPixel(surface)
        renderer.createEglSurface(surface)
    }

    override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) = keepEveryPixel(surface)

    override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
        // The GL thread must stop drawing before the surface goes away.
        val released = CountDownLatch(1)
        renderer.releaseEglSurface { released.countDown() }
        released.await(1, TimeUnit.SECONDS)
        return true
    }

    override fun onSurfaceTextureUpdated(surface: SurfaceTexture) = Unit

    fun release() = renderer.release()
}
