/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import org.desklink.mobile.NetworkPacket
import org.desklink.mobile.plugins.desksettings.Asks
import org.desklink.mobile.protocol.desklinkv9.DeskLinkProtocol
import org.json.JSONObject

/**
 * `desklink.fix.request {f, id, fix, n}` (docs/HEALTH.md section 4): a peer asks this device's person to fix ONE named requirement.
 * It is a request, never a command: [fixName] only ever selects a row of [FixTargets], and nothing here is shown to the person
 * except words built locally from the closed names.
 */
data class FixRequest(val feature: String, val id: String, val fixName: String, val nonce: Long) {
    val fix: Health.Fix? get() = Health.Fix.of(fixName)

    fun toPacket(): NetworkPacket = NetworkPacket(DeskLinkProtocol.PACKET_TYPE_FIX_REQUEST).apply {
        this["f"] = feature
        this["id"] = id
        this["fix"] = fixName
        this["n"] = nonce
    }

    companion object {
        /** The request in [body], or null when `f`, `id` or `fix` is not a short token (there is then nothing to answer). */
        fun parse(body: JSONObject): FixRequest? {
            val f = (if (body.opt("f") == "*") "*" else Health.token(body.opt("f"))) ?: return null
            val id = Health.token(body.opt("id")) ?: return null
            val fix = Health.token(body.opt("fix")) ?: return null
            val n = (body.opt("n") as? Number)?.toLong() ?: 0L
            return FixRequest(f, id, fix, n)
        }

        fun parse(np: NetworkPacket): FixRequest? = parse(
            JSONObject().put("f", np.getStringOrNull("f")).put("id", np.getStringOrNull("id")).put("fix", np.getStringOrNull("fix"))
                .put("n", np.getLong("n", 0L)),
        )

        /** What the request would do on this phone, decided before anything is shown. Pure. */
        enum class Verdict { UNSUPPORTED, ALREADY_FINE, PROMPT }

        /**
         * [unmet]: the requirement ids this phone lacks now ([LocalHealth.req]); [switchOn]: whether a per-desk switch of [Asks.Feature]
         * is already on. A request that names a feature, id or fix outside the closed tables, a fix with no row here, or an id whose
         * own fix is another one (it did not come from the table) is `unsupported`: dropped, logged and answered in the report.
         */
        fun decide(r: FixRequest, unmet: Set<String>, switchOn: (Asks.Feature) -> Boolean): Verdict {
            val fix = r.fix ?: return Verdict.UNSUPPORTED
            val plan = FixTargets.plan(fix) ?: return Verdict.UNSUPPORTED
            if (r.feature != "*" && r.feature !in Neutral.KEYS) return Verdict.UNSUPPORTED
            if (Health.requirement(r.id)?.fix != fix) return Verdict.UNSUPPORTED
            val fine = if (plan.target == FixTargets.Target.SWITCH) switchOn(plan.feature!!) else r.id !in unmet
            return if (fine) Verdict.ALREADY_FINE else Verdict.PROMPT
        }
    }
}

/**
 * The receiver's limits on prompts (docs/HEALTH.md section 5): a repeat of one `(peer, f, id)` within [DEDUPE_MS] is dropped, and
 * at most [CAP] prompts an hour per peer, so a buggy or hostile peer cannot fill the shade.
 */
class FixPromptGate(private val now: () -> Long = System::currentTimeMillis) {
    enum class Verdict { SHOW, REPEAT, CAPPED }

    private val last = HashMap<String, Long>()
    private val shown = HashMap<String, ArrayDeque<Long>>()

    @Synchronized
    fun admit(peer: String, feature: String, id: String): Verdict {
        val t = now()
        val key = "$peer|$feature|$id"
        last[key]?.let { if (t - it in 0 until DEDUPE_MS) return Verdict.REPEAT }
        val times = shown.getOrPut(peer) { ArrayDeque() }
        while (times.isNotEmpty() && t - times.first() >= HOUR_MS) times.removeFirst()
        if (times.size >= CAP) return Verdict.CAPPED
        times.addLast(t)
        last[key] = t
        return Verdict.SHOW
    }

    @Synchronized
    fun forget(peer: String) {
        shown.remove(peer)
        last.keys.removeAll { it.startsWith("$peer|") }
    }

    companion object {
        const val DEDUPE_MS = Asks.DEDUPE_MS
        const val CAP = 6
        const val HOUR_MS = 3_600_000L
    }
}
