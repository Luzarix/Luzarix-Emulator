// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package com.luzarix.ime;

import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.hardware.display.DisplayManager;
import android.os.Handler;
import android.os.PersistableBundle;
import android.view.Display;

import org.json.JSONException;
import org.json.JSONObject;

/**
 * What the device's window on the host follows: how the picture is turned, and the text on the clipboard. Android tells
 * both to the current input method without a permission and without a notice on the screen. Everything here runs on the
 * main thread.
 */
final class DeviceWatch implements DisplayManager.DisplayListener, ClipboardManager.OnPrimaryClipChangedListener {
    interface Listener {
        void changed(JSONObject event);
    }

    /** The host takes at most this much text, as Android does between processes. */
    private static final int MAX_CHARACTERS = 256 * 1024;

    private final Context context;
    private final Handler main;
    private final Listener listener;
    private final DisplayManager displays;
    private final ClipboardManager clipboard;
    private int rotation = -1;
    private String fromHost;

    DeviceWatch(Context context, Handler main, Listener listener) {
        this.context = context;
        this.main = main;
        this.listener = listener;
        this.displays = context.getSystemService(DisplayManager.class);
        this.clipboard = context.getSystemService(ClipboardManager.class);
    }

    void start() {
        displays.registerDisplayListener(this, main);
        clipboard.addPrimaryClipChangedListener(this);
        turned();
    }

    void stop() {
        displays.unregisterDisplayListener(this);
        clipboard.removePrimaryClipChangedListener(this);
    }

    /** Tells the present state again: the agent has just connected. */
    void repeat() {
        rotation = -1;
        turned();
    }

    /** The text on the clipboard; empty without one. */
    String text() {
        ClipData clip = clipboard.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return "";
        }
        CharSequence text = clip.getItemAt(0).coerceToText(context);
        if (text == null) {
            return "";
        }
        return text.length() > MAX_CHARACTERS ? text.subSequence(0, MAX_CHARACTERS).toString() : text.toString();
    }

    /** Puts the host's text on the clipboard; the host does not hear of it again. */
    void setText(String text) {
        fromHost = text;
        clipboard.setPrimaryClip(ClipData.newPlainText("text", text));
    }

    @Override
    public void onDisplayAdded(int displayId) {
    }

    @Override
    public void onDisplayRemoved(int displayId) {
    }

    @Override
    public void onDisplayChanged(int displayId) {
        if (displayId == Display.DEFAULT_DISPLAY) {
            turned();
        }
    }

    private void turned() {
        Display display = displays.getDisplay(Display.DEFAULT_DISPLAY);
        if (display == null || display.getRotation() == rotation) {
            return;
        }
        rotation = display.getRotation();
        tell("rotation", rotation, false);
    }

    @Override
    public void onPrimaryClipChanged() {
        ClipDescription description = clipboard.getPrimaryClipDescription();
        if (description == null || !description.hasMimeType("text/*")) {
            return;
        }
        String text = text();
        if (text.equals(fromHost)) {
            return;
        }
        fromHost = null;
        PersistableBundle extras = description.getExtras();
        boolean sensitive = extras != null && extras.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE);
        tell("clipboard", text.length(), sensitive);
    }

    /** `{"event": "rotation", "value": 1}` or `{"event": "clipboard", "value": <characters>, "sensitive": false}`. */
    private void tell(String event, int value, boolean sensitive) {
        try {
            JSONObject line = new JSONObject().put("event", event).put("value", value);
            if (event.equals("clipboard")) {
                line.put("sensitive", sensitive);
            }
            listener.changed(line);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }
}
