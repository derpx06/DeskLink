/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.legacy

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.height
import androidx.compose.ui.draw.clip
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DeskScreenFrame
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.components.dismissKeyboardOnScroll
import androidx.compose.ui.semantics.liveRegion

/** An app whose notifications can be shared: its [pkg], the [name] shown, an [icon] (null until drawn) and whether it is chosen. */
class FilterApp(val pkg: String, val name: String, val icon: ImageBitmap?, val enabled: Boolean)

/** The privacy choices of one app, as the old "Privacy options" dialog held them. */
class AppPrivacy(val blockContents: Boolean, val blockImages: Boolean)

/**
 * "Choose apps": the switch for sending only while the screen is off, the apps (All first, then one flat row each, filtered by the
 * search field), and a long press on an app for its privacy options. [apps] is null while the list is still being read.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun NotificationFilterScreen(
    screenOffOnly: Boolean,
    allEnabled: Boolean,
    apps: List<FilterApp>?,
    privacyOf: (String) -> AppPrivacy,
    onBack: () -> Unit,
    onScreenOffOnly: (Boolean) -> Unit,
    onAll: (Boolean) -> Unit,
    onApp: (String, Boolean) -> Unit,
    onPrivacy: (String, contents: Boolean, images: Boolean) -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    var privacyFor by rememberSaveable { mutableStateOf<String?>(null) }
    org.desklink.mobile.ui.compose.screen.settings.SettingsFrame(title = stringResource(R.string.title_activity_notification_filter), onBack = onBack) {
        Box(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) {
            org.desklink.mobile.ui.compose.screen.settings.SettingsGroup { GroupRow(stringResource(R.string.show_notification_if_screen_off), checked = screenOffOnly, onClick = { onScreenOffOnly(!screenOffOnly) }) }
        }
        Text(stringResource(R.string.filter_apps_info), color = tokens.textDim, fontSize = 14.sp, lineHeight = 20.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
        DeskSearchField(query, { query = it }, stringResource(android.R.string.search_go), stringResource(R.string.palette_clear), Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
        if (apps == null) {
            Box(Modifier.fillMaxSize().padding(top = 48.dp), contentAlignment = Alignment.TopCenter) { CircularProgressIndicator(color = tokens.accent) }
        } else {
            val shown = remember(apps, query) { if (query.isBlank()) apps else apps.filter { it.name.contains(query.trim(), ignoreCase = true) } }
            if (apps.isEmpty() || (shown.isEmpty() && query.isNotBlank())) {
                Text(
                    if (apps.isEmpty()) stringResource(R.string.filter_no_apps) else stringResource(R.string.filter_no_match, query.trim()),
                    color = tokens.textDim, fontSize = 14.sp, lineHeight = 20.sp,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp).semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
                )
            }
            // One rounded surface for "All" and the apps: the first row rounds the top, the last the bottom, a hairline between rows.
            val count = shown.size + 1
            fun rowShape(i: Int) = androidx.compose.foundation.shape.RoundedCornerShape(
                topStart = if (i == 0) 24.dp else 0.dp, topEnd = if (i == 0) 24.dp else 0.dp,
                bottomStart = if (i == count - 1) 24.dp else 0.dp, bottomEnd = if (i == count - 1) 24.dp else 0.dp,
            )
            @Composable fun Rule(i: Int) { if (i < count - 1) Box(Modifier.fillMaxWidth().padding(start = 16.dp).height(1.dp).background(tokens.hairline)) }
            LazyColumn(Modifier.fillMaxSize().dismissKeyboardOnScroll(), contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 12.dp, end = 12.dp, bottom = 16.dp)) {
                item {
                    Column(Modifier.fillMaxWidth().clip(rowShape(0)).background(tokens.surface)) {
                        GroupRow(stringResource(R.string.all), plain = true, checked = allEnabled, onClick = { onAll(!allEnabled) })
                        Rule(0)
                    }
                }
                itemsIndexed(shown, key = { _, a -> a.pkg }) { index, app ->
                    val i = index + 1
                    val label = stringResource(R.string.privacy_options)
                    val tuneLabel = stringResource(R.string.privacy_options_for, app.name)
                    val priv = remember(app.pkg, privacyFor) { privacyOf(app.pkg) }
                    Column(Modifier.fillMaxWidth().clip(rowShape(i)).background(tokens.surface)) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Row(
                                Modifier.weight(1f).heightIn(min = 56.dp)
                                    .combinedClickable(role = Role.Checkbox, onLongClickLabel = label, onLongClick = { privacyFor = app.pkg }) { onApp(app.pkg, !app.enabled) }
                                    .semantics(mergeDescendants = true) { toggleableState = androidx.compose.ui.state.ToggleableState(app.enabled) }
                                    .padding(start = 16.dp, top = 8.dp, bottom = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(16.dp),
                            ) {
                                app.icon?.let { Image(it, contentDescription = null, modifier = Modifier.size(40.dp)) } ?: Box(Modifier.size(40.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(app.name, fontSize = 16.sp, lineHeight = 22.sp, color = tokens.text)
                                    if (priv.blockContents || priv.blockImages) Text(stringResource(R.string.filter_private_chip), fontSize = 12.sp, color = tokens.accentText)
                                }
                                androidx.compose.material3.Switch(checked = app.enabled, onCheckedChange = null, colors = org.desklink.mobile.ui.compose.components.deskSwitchColors())
                            }
                            // The privacy options were a long press only: a visible 48 dp button as well.
                            androidx.compose.material3.IconButton(onClick = { privacyFor = app.pkg }, modifier = Modifier.size(48.dp)) {
                                androidx.compose.material3.Icon(androidx.compose.ui.res.painterResource(R.drawable.sym_tune), contentDescription = tuneLabel, tint = tokens.textDim)
                            }
                        }
                        Rule(i)
                    }
                }
            }
        }
    }
    privacyFor?.let { pkg ->
        val name = apps?.firstOrNull { it.pkg == pkg }?.name
        var p by remember(pkg) { mutableStateOf(privacyOf(pkg)) }
        DeskDialog(
            onDismissRequest = { privacyFor = null },
            title = stringResource(R.string.privacy_options),
            text = {
                Column {
                    name?.let { Text(it, color = tokens.textDim, modifier = Modifier.padding(bottom = 4.dp)) }
                    Text(stringResource(R.string.set_privacy_options))
                    GroupRow(stringResource(R.string.block_contents), plain = true, checked = p.blockContents, onClick = { p = AppPrivacy(!p.blockContents, p.blockImages); onPrivacy(pkg, p.blockContents, p.blockImages) })
                    GroupRow(stringResource(R.string.block_images), plain = true, checked = p.blockImages, onClick = { p = AppPrivacy(p.blockContents, !p.blockImages); onPrivacy(pkg, p.blockContents, p.blockImages) })
                }
            },
            confirm = DialogAction(stringResource(R.string.ok)) { privacyFor = null },
        )
    }
}
