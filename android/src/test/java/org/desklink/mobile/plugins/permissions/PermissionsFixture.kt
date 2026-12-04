/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.permissions

import org.json.JSONArray
import org.json.JSONObject

/** The shared fixture `permissions.json` (docs/ANY-TO-ANY.md; identical copies in the workspace, the desktop and this app). */
internal object PermissionsFixture {
    val json: JSONObject = JSONObject(PermissionsFixture::class.java.getResourceAsStream("/shared/permissions.json")!!.bufferedReader().readText())

    fun strings(name: String): List<String> = json.getJSONArray(name).let { a: JSONArray -> (0 until a.length()).map { a.getString(it) } }

    fun map(name: String): Map<String, String> = json.getJSONObject(name).let { o -> o.keys().asSequence().associateWith { o.getString(it) } }
}
