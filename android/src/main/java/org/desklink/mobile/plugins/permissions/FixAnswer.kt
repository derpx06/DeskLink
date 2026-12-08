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
 * this device cannot show. A report, never a command.
 */
data class FixAnswer(val feature: String, val id: String, val answer: Answer) {
    enum class Answer(val wire: String) { DECLINED("declined"), UNSUPPORTED("unsupported") }

    fun toJson(): JSONObject = JSONObject().put("f", feature).put("id", id).put("a", answer.wire)

    companion object {
        const val MAX_ANS = 8

        fun toJson(list: List<FixAnswer>): JSONArray = JSONArray().also { a -> list.take(MAX_ANS).forEach { a.put(it.toJson()) } }

        /** At most [MAX_ANS] entries; one that is malformed (`f` not a neutral key, `id` not a short token, `a` unknown) is dropped. */
        fun parse(value: Any?): List<FixAnswer> {
            val items = value as? JSONArray ?: return emptyList()
            val out = ArrayList<FixAnswer>()
            for (i in 0 until minOf(items.length(), MAX_ANS)) {
                val e = items.optJSONObject(i) ?: continue
                val f = (e.opt("f") as? String)?.takeIf { it in Neutral.KEYS } ?: continue
                val id = Health.token(e.opt("id")) ?: continue
                val a = Answer.entries.firstOrNull { it.wire == e.opt("a") } ?: continue
                out += FixAnswer(f, id, a)
            }
            return out
        }
    }
}
