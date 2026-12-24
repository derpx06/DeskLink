/*
 * SPDX-FileCopyrightText: 2026 Saul Cintero Chocarro <scintero@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.share

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.res.vectorResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.extensions.safeDrawingBottomPadding
import org.desklink.mobile.ui.compose.DeskLinkTheme
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.components.FlatDivider
import androidx.compose.foundation.clickable
import org.desklink.mobile.ui.compose.components.GlyphSquircle
import org.desklink.mobile.ui.compose.tokens
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.material3.Icon
import androidx.compose.ui.res.painterResource
import org.desklink.mobile.ui.compose.components.DeskLinkThemePreviews
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.model.device.DeviceUiModel
import org.desklink.mobile.R

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShareScreen(
    devices: List<DeviceUiModel>,
    intentHasUrl: Boolean,
    isRefreshing: Boolean,
    onDeviceClick: (String) -> Unit,
    onRefresh: () -> Unit,
    /** The share is being read: the list is covered and cannot be tapped again. */
    isSending: Boolean = false,
) {
    val state = rememberLazyListState()
    val sectionTitle = if (intentHasUrl) {
        "${stringResource(id = R.string.unreachable_device_url_share_text)} ${stringResource(id = R.string.share_to)}"
    } else {
        stringResource(id = R.string.share_to)
    }

    ShareScreenContent(
        state = state,
        isRefreshing = isRefreshing,
        sectionTitle = sectionTitle,
        devices = devices,
        onDeviceClick = onDeviceClick,
        onRefresh = onRefresh,
        isSending = isSending,
    )
}

@Composable
private fun ShareScreenContent(
    state: LazyListState,
    isRefreshing: Boolean,
    sectionTitle: String,
    devices: List<DeviceUiModel>,
    onDeviceClick: (String) -> Unit,
    onRefresh: () -> Unit,
    isSending: Boolean = false,
) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    PullToRefreshBox(
        modifier = Modifier.widthIn(max = 560.dp),
        isRefreshing = isRefreshing,
        onRefresh = onRefresh,
    ) {
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(
                    top = 4.dp,
                    start = 12.dp,
                    end = 12.dp
                ),
            contentPadding = safeDrawingBottomPadding(),
            state = state
        ) {
            item {
                org.desklink.mobile.ui.compose.screen.tabs.SerifTitle(sectionTitle, Modifier.padding(top = 8.dp, bottom = 16.dp), size = 32)
            }
            if (devices.isEmpty()) item(key = "none") {
                // A dead end from another app's share sheet: say why, and the two things that help.
                org.desklink.mobile.ui.compose.components.EmptyState(R.drawable.sym_desktop_windows, stringResource(R.string.share_none_title), stringResource(R.string.share_none_body)) {
                    org.desklink.mobile.ui.compose.SecondaryButton(stringResource(R.string.refresh), onRefresh, tonal = true, height = 48.dp, icon = R.drawable.sym_refresh)
                }
            }
            itemsIndexed(
                items = devices,
                key = { _, device -> device.id }
            ) { i, device ->
                // One grouped surface: the first row rounds the top, the last the bottom.
                Box(Modifier.clip(org.desklink.mobile.ui.compose.screen.tabs.groupShape(i == 0, i == devices.lastIndex)).background(tokens.surface)) {
                    ShareScreenRow(device, divider = i < devices.lastIndex, onClick = { if (!isSending) onDeviceClick(device.id) })
                }
            }
        }
    }
    if (isSending) {
        val label = stringResource(R.string.share_preparing)
        Box(Modifier.fillMaxSize().background(tokens.bg.copy(alpha = 0.86f)).clickable(enabled = false) {}.semantics { liveRegion = LiveRegionMode.Polite; contentDescription = label }, contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                androidx.compose.material3.CircularProgressIndicator(color = tokens.accent, strokeWidth = 3.dp)
                Text(label, style = DeskLinkType.rowTitle, color = tokens.text)
            }
        }
    }
    }
}

/** A computer to send to: its glyph on a tile, its name, and in coral why it cannot be reached; 64 dp tall, the whole row is the button. */
@Composable
internal fun ShareScreenRow(device: DeviceUiModel, divider: Boolean = true, onClick: () -> Unit) {
    val t = tokens
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = 64.dp)
                .clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClick)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            val tint = t.hueTint(if (device.isReachable) IconHues.computer else IconHues.more)
            if (device.icon > 0) IconTile(device.icon, size = 38.dp, radius = 11.dp, container = tint.tile, content = tint.glyph)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(device.name, style = DeskLinkType.rowTitle, color = t.text)
                if (!device.isReachable) {
                    Text(stringResource(id = R.string.device_not_reachable), style = DeskLinkType.rowSummary, color = t.coralText)
                }
            }
            Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textDim, modifier = Modifier.size(24.dp))
        }
        if (divider) org.desklink.mobile.ui.compose.components.Hairline(Modifier.padding(start = 66.dp))
    }
}

@DeskLinkThemePreviews
@Composable
private fun ShareScreenPreview() {
    DeskLinkTheme(context = LocalContext.current) {
        ShareScreenContent(
            state = rememberLazyListState(),
            isRefreshing = false,
            sectionTitle = stringResource(id = R.string.share_to),
            devices = listOf(
                DeviceUiModel(
                    id = "_2504584b_6aa2_3cd6_bd1b_5e958aa6cd23_",
                    icon = R.drawable.ic_device_laptop_32dp,
                    name = "Device 1",
                    summaryRes = 0,
                    isReachable = true,
                    isPaired = true,
                ),
                DeviceUiModel(
                    id = "_2504584b_6aa2_3cd6_bd1b_5e958aa6cd24_",
                    icon = R.drawable.ic_device_phone_32dp,
                    name = "Device 2",
                    summaryRes = 0,
                    isReachable = true,
                    isPaired = true,
                )
            ),
            onDeviceClick = { /* Do nothing */ },
            onRefresh = { /* Do nothing */ }
        )
    }
}
