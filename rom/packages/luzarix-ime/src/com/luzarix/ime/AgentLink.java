// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package com.luzarix.ime;

import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.util.Log;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The connection to luzarix-agent: the abstract socket {@code @luzarix-ime}, where the agent (which checks that the
 * peer is this package) sends requests and reads {@code {"id", "ok"}} or {@code {"id", "error"}} back:
 * {@code {"id", "text"}} (into the field), {@code {"id", "method": "clipboard.get"}} (answers with {@code "text"}),
 * {@code {"id", "method": "clipboard.set", "text"}}. What changes in between goes out as {@code {"event", …}}
 * ({@link DeviceWatch}). Connects again while the input method lives.
 */
final class AgentLink {
    interface Sink {
        /** null when the text went into the field; otherwise the reason (`no_field`). */
        String commit(String text);

        /** The text on the clipboard, null when Android did not give it. */
        String clipboard();

        /** null when the text is on the clipboard now; otherwise the reason. */
        String setClipboard(String text);

        /** The agent has just connected. */
        void connected();
    }

    private static final String TAG = "LuzarixIme";
    private static final String SOCKET = "luzarix-ime";
    private static final long RETRY_MS = 2000;

    private final Sink sink;
    private final ExecutorService events = Executors.newSingleThreadExecutor();
    private volatile boolean running;
    private volatile LocalSocket socket;

    AgentLink(Sink sink) {
        this.sink = sink;
    }

    void start() {
        running = true;
        Thread thread = new Thread(this::loop, "luzarix-ime-agent");
        thread.setDaemon(true);
        thread.start();
    }

    void stop() {
        running = false;
        events.shutdown();
        LocalSocket current = socket;
        if (current != null) {
            try {
                current.close();
            } catch (IOException ignored) {
                // closing anyway
            }
        }
    }

    private void loop() {
        while (running) {
            try (LocalSocket connection = new LocalSocket()) {
                connection.connect(new LocalSocketAddress(SOCKET, LocalSocketAddress.Namespace.ABSTRACT));
                socket = connection;
                sink.connected();
                serve(connection);
            } catch (IOException e) {
                // the agent is not there yet, or went away
            } finally {
                socket = null;
            }
            if (running) {
                try {
                    Thread.sleep(RETRY_MS);
                } catch (InterruptedException e) {
                    return;
                }
            }
        }
    }

    private void serve(LocalSocket connection) throws IOException {
        BufferedReader reader = new BufferedReader(
                new InputStreamReader(connection.getInputStream(), StandardCharsets.UTF_8));
        String line;
        while (running && (line = reader.readLine()) != null) {
            JSONObject answer = new JSONObject();
            try {
                JSONObject request = new JSONObject(line);
                answer.put("id", request.optLong("id"));
                String error = run(request, answer);
                if (error == null) {
                    answer.put("ok", true);
                } else {
                    answer.put("error", error);
                }
            } catch (JSONException e) {
                Log.w(TAG, "unreadable request from the agent");
                continue;
            }
            write(connection, answer);
        }
    }

    /** null when done; otherwise the reason. */
    private String run(JSONObject request, JSONObject answer) throws JSONException {
        switch (request.optString("method")) {
            case "":
                return sink.commit(request.getString("text"));
            case "clipboard.get":
                String text = sink.clipboard();
                answer.put("text", text);
                return text == null ? "failed" : null;
            case "clipboard.set":
                return sink.setClipboard(request.getString("text"));
            default:
                return "not_supported";
        }
    }

    /** Sends an event when the agent is there. Called on the main thread, so it goes out on another one, in order. */
    void tell(JSONObject event) {
        LocalSocket current = socket;
        if (current == null || events.isShutdown()) {
            return;
        }
        events.execute(() -> {
            try {
                write(current, event);
            } catch (IOException e) {
                // the agent went away; it hears the state again when it is back
            }
        });
    }

    private synchronized void write(LocalSocket connection, JSONObject line) throws IOException {
        OutputStream out = connection.getOutputStream();
        out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
        out.flush();
    }
}
