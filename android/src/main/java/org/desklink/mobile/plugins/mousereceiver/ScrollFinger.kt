/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.mousereceiver

import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sign

/**
 * A desk's wheel as one finger that stays down for the whole scroll. Android ends the gesture in progress when another
 * begins, so a swipe per batch of wheel steps was cut off by the next one: part of every step was lost and each swipe had
 * to get past the touch slop again. Pure: [step] says what the finger does in the next frame.
 */
internal class ScrollFinger {
    /** From ([fromX], [fromY]) to ([x], [y]); [down]: it touches there first; [lift]: it leaves the screen after. */
    data class Move(val fromX: Int, val fromY: Int, val x: Int, val y: Int, val down: Boolean, val lift: Boolean)

    private var owedX = 0f
    private var owedY = 0f
    private var x = 0
    private var y = 0
    private var still = 0
    var isDown = false
        private set

    fun add(dx: Float, dy: Float) {
        owedX += dx
        owedY += dy
    }

    /** Whether another frame is needed. */
    val busy: Boolean get() = isDown || abs(owedX) >= 1 || abs(owedY) >= 1

    /**
     * The next frame. A new touch starts at the pointer ([atX], [atY]), inside [inset] of a [width] x [height] screen (its very
     * edge is the system's: home, back, the shade); [slop] is what an app ignores before it scrolls.
     */
    fun step(atX: Int, atY: Int, width: Int, height: Int, inset: Int, slop: Int): Move? {
        val far = hypot(owedX, owedY)
        if (far < 1) {
            if (!isDown) return null
            // It rests before it leaves, or the page would fly on.
            return if (++still < REST) null else up()
        }
        still = 0
        val down = !isDown
        if (down) {
            x = start(atX, width, inset)
            y = start(atY, height, inset)
            owedX += sign(owedX) * slop * abs(owedX) / far
            owedY += sign(owedY) * slop * abs(owedY) / far
            isDown = true
        }
        val fromX = x
        val fromY = y
        // Most of the way at once, the rest in the next frames: quick to begin, soft to end.
        val part = (hypot(owedX, owedY).let { maxOf(it * PART, LEAST) / it }).coerceAtMost(1f)
        x = (x + owedX * part).roundToInt().coerceIn(1, (width - 2).coerceAtLeast(1))
        y = (y + owedY * part).roundToInt().coerceIn(1, (height - 2).coerceAtLeast(1))
        // At the edge of the screen: it lifts, and goes on from the pointer.
        val stuck = (x == fromX && y == fromY)
        owedX -= x - fromX
        owedY -= y - fromY
        if (stuck) {
            // Down at the edge itself with nowhere to go (a tiny screen): nothing more can be done.
            if (down) forget()
            return up(fromX, fromY, down)
        }
        return Move(fromX, fromY, x, y, down, lift = false)
    }

    /** The finger leaves now (a tap, a drag or the end of the session comes); null when it is not down. */
    fun end(): Move? {
        forget()
        return if (isDown) up() else null
    }

    /** Inside [inset], and always on the screen: a touch begun past it was owed the way back, and a tiny screen scrolled for ever. */
    private fun start(at: Int, size: Int, inset: Int): Int {
        val first = inset.coerceIn(1, (size / 2).coerceAtLeast(1))
        return at.coerceIn(first, minOf(size - first, size - 2).coerceAtLeast(first))
    }

    private fun forget() {
        owedX = 0f
        owedY = 0f
    }

    private fun up(fromX: Int = x, fromY: Int = y, down: Boolean = false): Move {
        isDown = false
        still = 0
        return Move(fromX, fromY, x, y, down, lift = true)
    }

    companion object {
        const val FRAME_MS = 16L
        private const val PART = 0.4f
        private const val LEAST = 6f
        /** Frames of rest before it lifts: long enough that no app takes the end for a throw. */
        private const val REST = 8
    }
}
