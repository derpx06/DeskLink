/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.border
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import org.desklink.mobile.ui.compose.DeskButtonStyle
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.StadiumButton
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.isHighContrast

/** Screenshot and test support: true draws every [DeskDialog] inline over its screen instead of in a window of its own. */
internal val LocalInlineDialogs = androidx.compose.runtime.compositionLocalOf { false }

/** One button of a [DeskDialog]: [destructive] makes a confirm the coral one (remove, unpair, close). */
class DialogAction(val label: String, val enabled: Boolean = true, val destructive: Boolean = false, val onClick: () -> Unit)

/**
 * The one dialog: a 24 dp card on the raised surface, a 20 sp title, an optional body ([text], scrolls when a big font or
 * a landscape phone leaves no room), then stadium buttons at the end: [dismiss] outlined, [confirm] filled (coral when destructive).
 * Both wrap onto a second line at a large font instead of being cut. A dialog that only informs passes [confirm] alone; one
 * that waits for something passes neither.
 */
@Composable
fun DeskDialog(
    onDismissRequest: () -> Unit,
    title: String? = null,
    confirm: DialogAction? = null,
    dismiss: DialogAction? = null,
    /** A third, quiet choice (text only) before the other two: "App info" beside Open and Cancel. */
    extra: DialogAction? = null,
    /** A fourth, quiet choice after [extra] ("Always allow" beside "View only"). */
    extra2: DialogAction? = null,
    properties: DialogProperties = DialogProperties(),
    /** Taps are dropped while another window covers this one (a dialog that sends or approves something on a tap). */
    protectTouches: Boolean = false,
    text: (@Composable () -> Unit)? = null,
) {
    if (LocalInlineDialogs.current) {
        // A screenshot or a test draws the card where it is (a dialog window is not in the picture of the screen).
        Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color.Black.copy(alpha = 0.48f)), contentAlignment = androidx.compose.ui.Alignment.Center) {
            Box(Modifier.padding(24.dp)) { DeskDialogCardWith(title, confirm, dismiss, extra, text, extra2) }
        }
        return
    }
    Dialog(onDismissRequest = onDismissRequest, properties = properties) {
        BlurBehindWindow()
        if (protectTouches) {
            val view = androidx.compose.ui.platform.LocalView.current
            androidx.compose.runtime.SideEffect { view.filterTouchesWhenObscured = true }
            ObscuredTouchHint((view.parent as? androidx.compose.ui.window.DialogWindowProvider)?.window, view.context)
        }
        DeskDialogCardWith(title, confirm, dismiss, extra, text, extra2)
    }
}

/** A gentle blur of what is behind a dialog or sheet window (Android 12+, where the system allows window blur); the dim stays as the scrim. */
@Composable
internal fun BlurBehindWindow(radius: androidx.compose.ui.unit.Dp = 16.dp) {
    val view = androidx.compose.ui.platform.LocalView.current
    val px = with(androidx.compose.ui.platform.LocalDensity.current) { radius.roundToPx() }
    androidx.compose.runtime.SideEffect {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S) {
            val window = (view.parent as? androidx.compose.ui.window.DialogWindowProvider)?.window ?: return@SideEffect
            window.addFlags(android.view.WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
            window.attributes = window.attributes.also { it.blurBehindRadius = px }
        }
    }
}

/** The dialog's card on its own (the window around it is the system's), so a screenshot test can draw it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun DeskDialogCard(title: String?, confirm: DialogAction?, dismiss: DialogAction?, text: (@Composable () -> Unit)?) = DeskDialogCardWith(title, confirm, dismiss, null, text)

/** [DeskDialogCard] with a third, quiet [extra] choice before the other two. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun DeskDialogCardWith(title: String?, confirm: DialogAction?, dismiss: DialogAction?, extra: DialogAction?, text: (@Composable () -> Unit)?, extra2: DialogAction? = null) {
    val t = tokens
    val shape = DeskLinkShape.hero
    val inline = LocalInlineDialogs.current
    // Enters at 0.96 and fades in (a fade alone when motion is reduced); a screenshot or test draws it already there.
    val enter = remember { Animatable(if (inline) 1f else 0f) }
    val reduced = org.desklink.mobile.ui.compose.LocalReducedMotion.current
    LaunchedEffect(Unit) { if (reduced) enter.snapTo(1f) else enter.animateTo(1f, tween(220, easing = FastOutSlowInEasing)) }
    // Glass-strong on the raised surface (a dialog window has no page behind it to see through), a hairline, 28 dp corners.
    Column(
        Modifier.widthIn(max = 560.dp)
            .graphicsLayer { alpha = enter.value; if (!reduced) { val k = 0.96f + 0.04f * enter.value; scaleX = k; scaleY = k } }
            // 8 dp is all the shadow a Compose dialog window has room for: more is cut off in a straight line.
            .shadow(if (t.isHighContrast) 0.dp else 8.dp, shape, clip = false)
            .clip(shape).background(t.surface2).background(t.glassStrong)
            .border(1.dp, if (t.isHighContrast) t.hairlineStrong else t.hairline, shape)
            .padding(start = 24.dp, end = 24.dp, top = 24.dp, bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        run {
            title?.let { Text(it, style = org.desklink.mobile.ui.compose.DeskLinkType.dialogTitle, maxLines = 4, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() }) }
            text?.let {
                // Scrolls here, so the buttons below always stay on screen. A fade and a chevron at an edge say there is more.
                val scroll = rememberScrollState()
                Box(Modifier.fillMaxWidth().weight(1f, fill = false)) {
                    Column(Modifier.fillMaxWidth().heightIn(max = 420.dp).verticalScroll(scroll)) {
                        androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides t.textDim) {
                            androidx.compose.material3.ProvideTextStyle(org.desklink.mobile.ui.compose.DeskLinkType.lead) { it() }
                        }
                    }
                    if (scroll.canScrollBackward) ScrollCue(top = true, Modifier.align(androidx.compose.ui.Alignment.TopCenter))
                    if (scroll.canScrollForward) ScrollCue(top = false, Modifier.align(androidx.compose.ui.Alignment.BottomCenter))
                }
            }
            if (confirm != null || dismiss != null || extra != null || extra2 != null) {
                FlowRow(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, androidx.compose.ui.Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    extra?.let { org.desklink.mobile.ui.compose.DeskTextButton(it.label, it.onClick, enabled = it.enabled) }
                    extra2?.let { org.desklink.mobile.ui.compose.DeskTextButton(it.label, it.onClick, enabled = it.enabled) }
                    dismiss?.let { org.desklink.mobile.ui.compose.DeskTextButton(it.label, it.onClick, enabled = it.enabled) }
                    confirm?.let {
                        StadiumButton(it.label, it.onClick, style = if (it.destructive) DeskButtonStyle.Danger else DeskButtonStyle.Primary, height = 48.dp, enabled = it.enabled)
                    }
                }
            }
        }
    }
}

/**
 * The text field of the app (the shared glass field): glass fill, a hairline and 14 dp corners in the tokens (accent when focused, coral on [isError]).
 * A thin wrapper so a dialog, an editor and a sheet look the same; every parameter is the stock field's.
 */
@Composable
fun DeskTextField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    placeholder: String? = null,
    singleLine: Boolean = false,
    minLines: Int = 1,
    maxLines: Int = if (singleLine) 1 else Int.MAX_VALUE,
    isError: Boolean = false,
    supportingText: String? = null,
    textStyle: TextStyle = org.desklink.mobile.ui.compose.DeskLinkType.lede,
    placeholderStyle: TextStyle = textStyle,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    visualTransformation: VisualTransformation = VisualTransformation.None,
    trailingIcon: (@Composable () -> Unit)? = null,
    /** What a screen reader calls a field that has no [label] (a placeholder is not a name); defaults to the placeholder. */
    name: String? = null,
) {
    val t = tokens
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier.heightIn(min = 56.dp).let { m ->
            val spoken = name ?: placeholder
            if (label == null && spoken != null) m.semantics { contentDescription = spoken } else m
        },
        shape = androidx.compose.foundation.shape.RoundedCornerShape(14.dp),
        singleLine = singleLine,
        minLines = minLines,
        maxLines = maxLines,
        isError = isError,
        textStyle = textStyle.copy(color = t.text),
        label = label?.let { { Text(it) } },
        placeholder = placeholder?.let { { Text(it, style = placeholderStyle) } },
        supportingText = supportingText?.let { { Text(it, color = if (isError) t.red else t.textDim) } },
        keyboardOptions = keyboardOptions,
        keyboardActions = keyboardActions,
        visualTransformation = visualTransformation,
        trailingIcon = trailingIcon,
        colors = OutlinedTextFieldDefaults.colors(
            focusedTextColor = t.text, unfocusedTextColor = t.text,
            focusedBorderColor = t.accent, unfocusedBorderColor = t.hairline, errorBorderColor = t.red,
            focusedLabelColor = t.accentText, unfocusedLabelColor = t.textDim, errorLabelColor = t.red,
            focusedPlaceholderColor = t.textDim, unfocusedPlaceholderColor = t.textDim,
            cursorColor = t.accent, errorCursorColor = t.red,
            focusedContainerColor = t.glass, unfocusedContainerColor = t.glass, errorContainerColor = t.glass,
        ),
    )
}

/** A 36 dp fade into the card colour at the top or bottom of a scrolling body, with a chevron: "there is more this way". Decorative. */
@Composable
private fun ScrollCue(top: Boolean, modifier: Modifier) {
    val t = tokens
    Box(
        modifier.fillMaxWidth().heightIn(min = 36.dp).background(org.desklink.mobile.ui.compose.scrollFadeBrush(t.surface2, top)).clearAndSetSemantics { },
        contentAlignment = if (top) androidx.compose.ui.Alignment.TopCenter else androidx.compose.ui.Alignment.BottomCenter,
    ) {
        androidx.compose.material3.Icon(
            androidx.compose.ui.res.painterResource(if (top) org.desklink.mobile.R.drawable.sym_expand_less else org.desklink.mobile.R.drawable.sym_expand_more),
            contentDescription = null, tint = t.textDim, modifier = Modifier.size(20.dp),
        )
    }
}

/**
 * A protected dialog drops taps while another app's overlay covers it, in silence. The window still sees the touch with
 * FLAG_WINDOW_IS_OBSCURED before the view filters it, so say once per touch why nothing happened.
 */
@Composable
internal fun ObscuredTouchHint(window: android.view.Window?, context: android.content.Context) {
    androidx.compose.runtime.DisposableEffect(window) {
        val original = window?.callback
        if (window != null && original != null) {
            window.callback = object : android.view.Window.Callback by original {
                override fun dispatchTouchEvent(event: android.view.MotionEvent): Boolean {
                    if (event.actionMasked == android.view.MotionEvent.ACTION_DOWN && event.flags and android.view.MotionEvent.FLAG_WINDOW_IS_OBSCURED != 0) {
                        DeskToast.system(context, org.desklink.mobile.R.string.touch_obscured_hint)
                    }
                    return original.dispatchTouchEvent(event)
                }
            }
        }
        onDispose { if (window != null && original != null) window.callback = original }
    }
}
