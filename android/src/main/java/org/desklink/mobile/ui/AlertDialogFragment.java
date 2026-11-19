/*
 * SPDX-FileCopyrightText: 2019 Erik Duisters <e.duisters1@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui;

import android.annotation.SuppressLint;
import android.app.Dialog;
import android.content.DialogInterface;
import android.os.Bundle;

import androidx.annotation.NonNull;
import androidx.annotation.Nullable;
import androidx.annotation.StringRes;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import androidx.compose.ui.platform.ComposeView;
import androidx.compose.ui.platform.ViewCompositionStrategy;
import androidx.fragment.app.DialogFragment;

import org.desklink.mobile.R;
import org.desklink.mobile.ui.compose.components.AlertDialogCompose;

public class AlertDialogFragment extends DialogFragment {
    private static final String KEY_TITLE_RES_ID = "TitleResId";
    private static final String KEY_TITLE = "Title";
    private static final String KEY_MESSAGE_RES_ID = "MessageResId";
    private static final String KEY_POSITIVE_BUTTON_TEXT_RES_ID = "PositiveButtonResId";
    private static final String KEY_NEGATIVE_BUTTON_TEXT_RES_ID = "NegativeButtonResId";

    @StringRes private int titleResId;
    @Nullable private String title;
    @StringRes private int messageResId;
    @StringRes private int positiveButtonResId;
    @StringRes private int negativeButtonResId;

    @Nullable private Callback callback;

    public AlertDialogFragment() {
    }

    @Override
    public void onCreate(@Nullable Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        Bundle args = getArguments();

        if (args == null) {
            throw new RuntimeException("You need to instantiate a new AlertDialogFragment using AlertDialogFragment.Builder");
        }

        titleResId = args.getInt(KEY_TITLE_RES_ID);
        title = args.getString(KEY_TITLE);
        messageResId = args.getInt(KEY_MESSAGE_RES_ID);
        positiveButtonResId = args.getInt(KEY_POSITIVE_BUTTON_TEXT_RES_ID);
        negativeButtonResId = args.getInt(KEY_NEGATIVE_BUTTON_TEXT_RES_ID);
    }

    /**
     * The dialog is DeskLink's own Compose card ({@link AlertDialogCompose}) in a plain, transparent window: same title, message
     * and buttons as before, the same callbacks, and taps are dropped while another window covers it (and for a moment after it
     * appears) because a button here goes on to a permission or settings request.
     */
    @NonNull
    @Override
    public Dialog onCreateDialog(@Nullable Bundle savedInstanceState) {
        Dialog dialog = new Dialog(requireContext(), R.style.DeskLinkDialogWindow);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        return dialog;
    }

    @Nullable
    @Override
    public View onCreateView(@NonNull LayoutInflater inflater, @Nullable ViewGroup container, @Nullable Bundle savedInstanceState) {
        @SuppressLint("ResourceType")
        String titleString = titleResId > 0 ? getString(titleResId) : title;
        ComposeView view = new ComposeView(requireContext());
        view.setViewCompositionStrategy(ViewCompositionStrategy.DisposeOnViewTreeLifecycleDestroyed.INSTANCE);
        AlertDialogCompose.bind(
                view,
                titleString,
                messageResId != 0 ? getString(messageResId) : null,
                positiveButtonResId != 0 ? getString(positiveButtonResId) : null,
                negativeButtonResId != 0 ? getString(negativeButtonResId) : null,
                this::onPositive,
                this::onNegative,
                () -> {
                    if (getDialog() != null) getDialog().cancel();
                });
        return view;
    }

    @Override
    public void onStart() {
        super.onStart();
        Dialog dialog = getDialog();
        if (dialog != null && dialog.getWindow() != null) {
            dialog.getWindow().setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        }
    }

    /** The positive button: the callback may keep the dialog open by returning false. */
    void onPositive() {
        if (callback == null || callback.onPositiveButtonClicked()) {
            dismiss();
        }
    }

    void onNegative() {
        if (callback != null) {
            callback.onNegativeButtonClicked();
        }
        dismiss();
    }

    public void setCallback(@Nullable Callback callback) {
        this.callback = callback;
    }

    @Override
    public void onCancel(@NonNull DialogInterface dialog) {
        super.onCancel(dialog);

        if (callback != null) {
            callback.onCancel();
        }
    }

    @Override
    public void onDismiss(@NonNull DialogInterface dialog) {
        super.onDismiss(dialog);

        if (callback != null) {
            callback.onDismiss();
        }
    }

    public static abstract class AbstractBuilder<B extends AbstractBuilder<B, F>, F extends DialogFragment> {
        final Bundle args;

        AbstractBuilder() {
            args = new Bundle();
        }

        public abstract B getThis();

        public B setTitle(@StringRes int titleResId) {
            args.putInt(KEY_TITLE_RES_ID, titleResId);
            return getThis();
        }

        public B setTitle(@NonNull String title) {
            args.putString(KEY_TITLE, title);
            return getThis();
        }

        public B setMessage(@StringRes int messageResId) {
            args.putInt(KEY_MESSAGE_RES_ID, messageResId);
            return getThis();
        }

        public B setPositiveButton(@StringRes int positiveButtonResId) {
            args.putInt(KEY_POSITIVE_BUTTON_TEXT_RES_ID, positiveButtonResId);
            return getThis();
        }

        public B setNegativeButton(@StringRes int negativeButtonResId) {
            args.putInt(KEY_NEGATIVE_BUTTON_TEXT_RES_ID, negativeButtonResId);
            return getThis();
        }

        protected abstract F createFragment();

        public F create() {
            F fragment = createFragment();
            fragment.setArguments(args);

            return fragment;
        }
    }

    public static class Builder extends AbstractBuilder<Builder, AlertDialogFragment> {
        @Override
        public Builder getThis() {
            return this;
        }

        @Override
        protected AlertDialogFragment createFragment() {
            return new AlertDialogFragment();
        }
    }

    public static abstract class Callback {
        // Return true to close the dialog, or false ot keep it open
        public boolean onPositiveButtonClicked() { return true; }
        public void onNegativeButtonClicked() { }
        public void onDismiss() {}
        public void onCancel() {}
    }
}
