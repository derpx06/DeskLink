/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import org.json.JSONArray
import org.json.JSONObject

/**
 * What a device tells the asker about a `desklink.fix.request` it did not act on, in its next `desklink.permissions` report
 * (`ans`, docs/HEALTH.md section 4): `declined` when its person tapped Not now, `unsupported` when the request named something
 * this device cannot show, `limited` when it asked too often. `n` is the request's nonce. A report, never a command.
 */
data class FixAnswer(val feature: String, val id: String, val answer: Answer, val nonce: Long) {
    enum class Answer(val wire: String) { DECLINED("declined"), UNSUPPORTED("unsupported"), LIMITED("limited") }

    fun toJson(): JSONObject = JSONObject().put("f", feature).put("id", id).put("a", answer.wire).put("n", nonce)

    companion object {
        const val MAX_ANS = 8

        fun toJson(list: List<FixAnswer>): JSONArray = JSONArray().also { a -> list.take(MAX_ANS).forEach { a.put(it.toJson()) } }

        /** At most [MAX_ANS] entries; one that is malformed (`f`, `id` or `n` not a short token, `a` unknown) is dropped. */
        fun parse(value: Any?): List<FixAnswer> {
            val items = value as? JSONArray ?: return emptyList()
            val out = ArrayList<FixAnswer>()
            for (i in 0 until minOf(items.length(), MAX_ANS)) {
                val e = items.optJSONObject(i) ?: continue
                // Echoes the asker's own `f`, so any short token is kept: only the asker reads it, and only to find its pending ask.
                val f = (if (e.opt("f") == "*") "*" else Health.token(e.opt("f"))) ?: continue
                val id = Health.token(e.opt("id")) ?: continue
                val a = Answer.entries.firstOrNull { it.wire == e.opt("a") } ?: continue
                val n = (e.opt("n") as? Number)?.toLong() ?: continue
                out += FixAnswer(f, id, a, n)
            }
            return out
        }
    }
}
