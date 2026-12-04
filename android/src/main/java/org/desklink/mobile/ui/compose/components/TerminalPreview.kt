/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.components

import android.content.Context
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.heightIn
import org.desklink.mobile.DeskLinkApplication
import org.desklink.mobile.R
import org.desklink.mobile.plugins.terminal.TerminalScreen
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.webrtc.terminal.TerminalLinkState
import org.desklink.mobile.webrtc.terminal.TerminalProtocol

/** A terminal session as a preview tile shows it. */
@Immutable
data class SessionPreview(
    val id: String,
    val name: String,
    /** ">_", "CC" or "CX". */
    val badge: String,
    /** Running, and the link to the computer is up. */
    val live: Boolean,
    /** The last lines on its screen; empty when this phone has not opened the session. */
    val lines: List<String>,
    val size: String,
    /** The last lines ask the person something (a y/n, an approval menu, a password): the card says so. */
    val waiting: Boolean = false,
    /** "You're here", "Open on another phone", "Ended", "Exited (1)": what the dot cannot say. Null for a plain running session. */
    val status: String? = null,
)

object SessionPreviews {
    /** Where the terminal screen keeps the names people give sessions (see TerminalActivity). */
    private const val LABEL_PREFS = org.desklink.mobile.helpers.PerPeerState.LABELS

    /**
     * The sessions on [deviceId], read without side effects: only screens this phone already has
     * are read, and nothing is attached or created. Empty unless the feature transport is up.
     */
    fun of(context: Context, deviceId: String, lineCount: Int = 5): List<SessionPreview> {
        val app = DeskLinkApplication.getInstance()
        if (app.getDevice(deviceId)?.hasActiveWebRtcFeatureTransport != true) return emptyList()
        val client = app.terminalClient(deviceId) ?: return emptyList()
        val state = client.state.value
        val labels = (context.applicationContext ?: context).getSharedPreferences(LABEL_PREFS, Context.MODE_PRIVATE)
        return state.sessions.filter { !it.gone }.map { session ->
            val screen = client.screenIfOpen(session.id) as? TerminalScreen
            val lines = screen?.tailLines(lineCount).orEmpty()
            val waiting = screen != null && isWaiting(session.attached, session.exitStatus, screen.tailLines(WAITING_LINES))
            SessionPreview(
                id = session.id,
                name = labels.getString(org.desklink.mobile.helpers.PerPeerState.labelKey(deviceId, session.id), null)
                    ?: agentName(context, session.title)
                    ?: session.cwd?.takeIf { it.isNotBlank() }
                    ?: session.title.ifBlank { session.id.take(8) },
                badge = badgeOf(session.title),
                live = session.exitStatus == null && state.link == TerminalLinkState.CONNECTED,
                lines = lines,
                size = context.getString(R.string.terminal_session_size, session.cols, session.rows),
                waiting = waiting,
            )
        }
    }

    /** The names people gave [deviceId]'s sessions, by session id. */
    fun labels(context: Context, deviceId: String): Map<String, String> =
        (context.applicationContext ?: context).getSharedPreferences(LABEL_PREFS, Context.MODE_PRIVATE).all
            .mapNotNull { (key, value) -> if (key.startsWith("$deviceId/") && value is String) key.removePrefix("$deviceId/") to value else null }
            .toMap()

    /** Names a session (blank clears the name); returns the stored name. The same names the tab's cards and the terminal screen show. */
    fun setLabel(context: Context, deviceId: String, sessionId: String, label: String): String {
        val trimmed = label.trim().take(60)
        val key = org.desklink.mobile.helpers.PerPeerState.labelKey(deviceId, sessionId)
        (context.applicationContext ?: context).getSharedPreferences(LABEL_PREFS, Context.MODE_PRIVATE).edit().apply {
            if (trimmed.isEmpty()) remove(key) else putString(key, trimmed)
        }.apply()
        return trimmed
    }

    /** The last lines the notification tracker looks at: a prompt older than these has been answered or scrolled away. */
    const val WAITING_LINES = 4

    /**
     * The card says "Waiting for your input" only for a session this phone is receiving right now (a frozen screen of one it
     * left is history) that has not exited, and whose last [WAITING_LINES] lines ask something.
     */
    fun isWaiting(attached: Boolean, exitStatus: Long?, tail: List<String>): Boolean =
        attached && exitStatus == null &&
            org.desklink.mobile.plugins.terminal.classifyAttention(tail.takeLast(WAITING_LINES).joinToString("\n")) == org.desklink.mobile.plugins.terminal.TerminalAttention.WAITING

    fun badgeOf(title: String) = when (title) {
        TerminalProtocol.LAUNCHER_CLAUDE -> "CC"
        TerminalProtocol.LAUNCHER_CODEX -> "CX"
        else -> ">_"
    }

    fun agentName(context: Context, title: String): String? = when (title) {
        TerminalProtocol.LAUNCHER_CLAUDE -> context.getString(R.string.terminal_launcher_claude)
        TerminalProtocol.LAUNCHER_CODEX -> context.getString(R.string.terminal_launcher_codex)
        else -> null
    }
}
