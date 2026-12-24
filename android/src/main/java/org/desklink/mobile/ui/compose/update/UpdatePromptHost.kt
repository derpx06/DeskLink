/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.update

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/**
 * The update sheet, hosted once at the root of the main screen over whatever opened first (docs/UPDATES.md 6.3). No tab, screen
 * or list contains update UI. Swipe down, back and a tap outside all call [UpdateSheetActions.onNotNow]; a required update is
 * only dismissed for this open. The system's animator scale applies to the slide (0 = it simply appears).
 */
@Composable
internal fun UpdatePromptHost(model: UpdateSheetModel?, actions: UpdateSheetActions) {
    if (model == null) return
    org.desklink.mobile.ui.compose.components.DeskBottomSheet(actions.onNotNow) {
        UpdateSheetContent(model, actions, Modifier.fillMaxWidth().verticalScroll(rememberScrollState()))
    }
}
