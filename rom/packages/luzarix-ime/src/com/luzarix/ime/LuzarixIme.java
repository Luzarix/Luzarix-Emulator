// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package com.luzarix.ime;

import android.inputmethodservice.InputMethodService;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Supplier;

/**
 * The board's input method: text from the host goes into the focused field as it is (any language, emoji,
 * passwords, WebView fields); keys of the board's keyboards pass through to the app. It shows no keyboard of its
 * own. The text comes from luzarix-agent over {@link AgentLink}, which also hears from it how the picture is turned and
 * what is on the clipboard ({@link DeviceWatch}).
 */
public final class LuzarixIme extends InputMethodService implements AgentLink.Sink {
    private static final String TAG = "LuzarixIme";
    private static final long MAIN_TIMEOUT_MS = 3000;

    private final Handler main = new Handler(Looper.getMainLooper());
    private AgentLink link;
    private DeviceWatch watch;
    private volatile boolean inputStarted;

    @Override
    public void onCreate() {
        super.onCreate();
        link = new AgentLink(this);
        watch = new DeviceWatch(this, main, link::tell);
        watch.start();
        link.start();
    }

    @Override
    public void onDestroy() {
        if (watch != null) {
            watch.stop();
        }
        if (link != null) {
            link.stop();
        }
        super.onDestroy();
    }

    @Override
    public boolean onEvaluateInputViewShown() {
        return false;
    }

    @Override
    public boolean onEvaluateFullscreenMode() {
        return false;
    }

    @Override
    public void onStartInput(EditorInfo attribute, boolean restarting) {
        super.onStartInput(attribute, restarting);
        inputStarted = attribute != null && attribute.inputType != EditorInfo.TYPE_NULL;
    }

    @Override
    public void onFinishInput() {
        inputStarted = false;
        super.onFinishInput();
    }

    @Override
    public String commit(String text) {
        String error = onMain(() -> {
            String reason = commitNow(text);
            return reason == null ? "" : reason;
        });
        return reason(error);
    }

    @Override
    public String clipboard() {
        return onMain(watch::text);
    }

    @Override
    public String setClipboard(String text) {
        return reason(onMain(() -> {
            watch.setText(text);
            return "";
        }));
    }

    @Override
    public void connected() {
        main.post(watch::repeat);
    }

    /** null for an empty outcome, `failed` for none. */
    private static String reason(String outcome) {
        if (outcome == null) {
            return "failed";
        }
        return outcome.isEmpty() ? null : outcome;
    }

    /** Runs on the main thread for the link's thread, which waits for the outcome; null when it failed or took too long. */
    private String onMain(Supplier<String> work) {
        AtomicReference<String> outcome = new AtomicReference<>();
        CountDownLatch done = new CountDownLatch(1);
        main.post(() -> {
            try {
                outcome.set(work.get());
            } catch (RuntimeException e) {
                Log.w(TAG, "a request of the agent failed", e);
            }
            done.countDown();
        });
        try {
            done.await(MAIN_TIMEOUT_MS, TimeUnit.MILLISECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        return outcome.get();
    }

    /** null when committed; otherwise why not. */
    private String commitNow(String text) {
        InputConnection connection = getCurrentInputConnection();
        if (connection == null || !inputStarted) {
            return "no_field";
        }
        connection.beginBatchEdit();
        boolean committed = connection.commitText(text, 1);
        connection.endBatchEdit();
        return committed ? null : "no_field";
    }
}
