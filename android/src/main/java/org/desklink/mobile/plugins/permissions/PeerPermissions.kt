/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/**
 * What each paired peer says it allows THIS device to do to it, by device id. In memory only (a peer reports again on every
 * feature-ready), forgotten on unpair like the peer's handover profile. The only thing a peer's report changes locally.
 * Observe [all] (a Compose `collectAsState`) to follow it live.
 *
 * A report from the peer's own `desklink.permissions` ([put]) always wins over one derived from an older peer's
 * `desklink.settings` ([putLegacy]).
 */
object PeerPermissions {
    private val state = MutableStateFlow<Map<String, PermissionReport>>(emptyMap())

    val all: StateFlow<Map<String, PermissionReport>> = state.asStateFlow()

    fun get(deviceId: String): PermissionReport? = state.value[deviceId]

    fun put(deviceId: String, report: PermissionReport) = state.update { it + (deviceId to report.copy(legacy = false)) }

    fun putLegacy(deviceId: String, report: PermissionReport) =
        state.update { if (it[deviceId]?.legacy == false) it else it + (deviceId to report.copy(legacy = true)) }

    fun forget(deviceId: String) = state.update { it - deviceId }

    /** Tests. */
    fun clear() = state.update { emptyMap() }
}
