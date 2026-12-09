/*
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.mousepad

import androidx.compose.runtime.mutableStateListOf
import org.desklink.mobile.NetworkPacket

enum class Mod { CTRL, ALT, SHIFT, SUPER }

/** Off, held for the next key only (tap), or held until tapped again (hold, or a quick double tap). */
enum class Latch { OFF, ONCE, LOCKED }

/**
 * Ctrl / Alt / Shift / Super toggles for keys a phone keyboard lacks. A tap latches one for the next key only,
 * like a phone's Shift, so Ctrl, then "c" sends Ctrl+C and nothing stays held; a long press or a quick second tap
 * locks it (Alt+Tab, Tab, Tab) until it is tapped again.
 */
class StickyModifiers {
    private val state = mutableStateListOf(Latch.OFF, Latch.OFF, Latch.OFF, Latch.OFF)
    private val lastTap = LongArray(4) { Long.MIN_VALUE }

    operator fun get(mod: Mod): Latch = state[mod.ordinal]
    fun isLocked(mod: Mod) = this[mod] == Latch.LOCKED

    var ctrl: Boolean
        get() = this[Mod.CTRL] != Latch.OFF
        set(v) { state[Mod.CTRL.ordinal] = if (v) Latch.ONCE else Latch.OFF }
    var alt: Boolean
        get() = this[Mod.ALT] != Latch.OFF
        set(v) { state[Mod.ALT.ordinal] = if (v) Latch.ONCE else Latch.OFF }
    var shift: Boolean
        get() = this[Mod.SHIFT] != Latch.OFF
        set(v) { state[Mod.SHIFT.ordinal] = if (v) Latch.ONCE else Latch.OFF }
    var meta: Boolean
        get() = this[Mod.SUPER] != Latch.OFF
        set(v) { state[Mod.SUPER.ordinal] = if (v) Latch.ONCE else Latch.OFF }

    val any: Boolean get() = state.any { it != Latch.OFF }

    /** A tap: off -> once; once -> locked when it follows a tap within [DOUBLE_TAP_MS], else off; locked -> off. */
    fun tap(mod: Mod, nowMs: Long) {
        val i = mod.ordinal
        state[i] = when (state[i]) {
            Latch.OFF -> Latch.ONCE
            Latch.ONCE -> if (nowMs - lastTap[i] <= DOUBLE_TAP_MS) Latch.LOCKED else Latch.OFF
            Latch.LOCKED -> Latch.OFF
        }
        lastTap[i] = nowMs
    }

    /** A long press: locked (or, when it already is, released). */
    fun hold(mod: Mod) {
        state[mod.ordinal] = if (state[mod.ordinal] == Latch.LOCKED) Latch.OFF else Latch.LOCKED
    }

    fun clear(mod: Mod) { state[mod.ordinal] = Latch.OFF }

    /** Adds the active modifiers to `np` and releases the one-shot ones; locked ones stay. */
    fun applyTo(np: NetworkPacket) {
        if (ctrl) np["ctrl"] = true
        if (alt) np["alt"] = true
        if (shift) np["shift"] = true
        if (meta) np["super"] = true
        for (i in state.indices) if (state[i] == Latch.ONCE) state[i] = Latch.OFF
    }

    companion object {
        const val DOUBLE_TAP_MS = 400L
    }
}
