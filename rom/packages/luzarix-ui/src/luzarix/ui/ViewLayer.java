// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package luzarix.ui;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/**
 * The view system's own picture of the screen: WindowManager asks every visible window's process for
 * its view hierarchy ({@code cmd window dump-visible-window-views}, the {@code ViewHierarchyEncoder}
 * stream of {@code ViewDebug.dumpv2}). It holds every View — also those hidden from accessibility —
 * with class, id, layout, visibility and state, but no texts (Android leaves user properties out).
 *
 * Stream: {@code window:left} / {@code window:top}, the root view's map ({@code M}, short keys and
 * typed values, key 0 ends it; children are nested maps), the {@code propertyIndex} map naming keys.
 */
final class ViewLayer {
    /** A View drawn on the screen, in screen coordinates. */
    static final class Visible {
        final String window;
        final String className;
        final String id;
        final int left, top, right, bottom;
        final boolean clickable, enabled, focusable;

        Visible(String window, String className, String id, int left, int top, int right, int bottom,
                boolean clickable, boolean enabled, boolean focusable) {
            this.window = window;
            this.className = className;
            this.id = id;
            this.left = left;
            this.top = top;
            this.right = right;
            this.bottom = bottom;
            this.clickable = clickable;
            this.enabled = enabled;
            this.focusable = focusable;
        }

        String bounds() {
            return "[" + left + "," + top + "][" + right + "," + bottom + "]";
        }
    }

    private ViewLayer() {
    }

    /** Every visible View of every visible window, parents first. */
    static List<Visible> visible(int screenWidth, int screenHeight) throws IOException {
        Process process = new ProcessBuilder("/system/bin/cmd", "window", "dump-visible-window-views")
                .redirectErrorStream(false).start();
        List<Visible> result = new ArrayList<>();
        try (ZipInputStream zip = new ZipInputStream(process.getInputStream())) {
            ZipEntry entry;
            while ((entry = zip.getNextEntry()) != null) {
                byte[] data = readAll(zip);
                Window window = decode(data);
                if (window.root != null) {
                    String name = entry.getName();
                    int space = name.indexOf(' ');
                    collect(window.root, space >= 0 ? name.substring(space + 1) : name, window.left, window.top,
                            new int[] {0, 0, screenWidth, screenHeight}, result);
                }
            }
        } finally {
            process.destroy();
        }
        return result;
    }

    private static byte[] readAll(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buffer = new byte[16384];
        int read;
        while ((read = in.read(buffer)) > 0) {
            out.write(buffer, 0, read);
        }
        return out.toByteArray();
    }

    // --- Decoding ------------------------------------------------------------------------------

    static final class Node {
        final Map<String, Object> props = new HashMap<>();
        final List<Node> children = new ArrayList<>();
    }

    static final class Window {
        int left, top;
        Node root;
    }

    static Window decode(byte[] data) {
        ByteBuffer in = ByteBuffer.wrap(data);              // big-endian, as DataOutputStream writes
        Map<Integer, Object> loose = new HashMap<>();
        List<Map<Integer, Object>> maps = new ArrayList<>();
        while (in.hasRemaining()) {
            byte tag = in.get();
            if (tag == 'M') {
                maps.add(map(in));
            } else if (tag == 'S') {
                short key = in.getShort();
                loose.put((int) key, value(in, in.get()));
            } else {
                throw new IllegalArgumentException("unexpected " + (char) tag + " at " + (in.position() - 1));
            }
        }
        Window window = new Window();
        if (maps.isEmpty()) {
            return window;
        }
        Map<Integer, String> names = new HashMap<>();
        for (Map.Entry<Integer, Object> entry : maps.remove(maps.size() - 1).entrySet()) {
            if (entry.getValue() instanceof String) {
                names.put(entry.getKey(), (String) entry.getValue());
            }
        }
        for (Map.Entry<Integer, Object> entry : loose.entrySet()) {
            String name = names.get(entry.getKey());
            if ("window:left".equals(name)) {
                window.left = ((Number) entry.getValue()).intValue();
            } else if ("window:top".equals(name)) {
                window.top = ((Number) entry.getValue()).intValue();
            }
        }
        window.root = maps.isEmpty() ? null : node(maps.get(0), names);
        return window;
    }

    private static Map<Integer, Object> map(ByteBuffer in) {
        Map<Integer, Object> values = new HashMap<>();
        while (true) {
            if (in.get() != 'S') {
                throw new IllegalArgumentException("expected a key at " + (in.position() - 1));
            }
            short key = in.getShort();
            if (key == 0) {
                return values;
            }
            values.put((int) key, value(in, in.get()));
        }
    }

    private static Object value(ByteBuffer in, byte tag) {
        switch (tag) {
            case 'M': return map(in);
            case 'Z': return in.get() != 0;
            case 'B': return in.get();
            case 'S': return in.getShort();
            case 'I': return in.getInt();
            case 'J': return in.getLong();
            case 'F': return in.getFloat();
            case 'D': return in.getDouble();
            case 'R': {
                byte[] text = new byte[in.getShort()];
                in.get(text);
                return new String(text, StandardCharsets.UTF_8);
            }
            default:
                throw new IllegalArgumentException("unknown value type " + (char) tag);
        }
    }

    @SuppressWarnings("unchecked")
    private static Node node(Map<Integer, Object> raw, Map<Integer, String> names) {
        Node node = new Node();
        TreeMap<Integer, Map<Integer, Object>> children = new TreeMap<>();
        for (Map.Entry<Integer, Object> entry : raw.entrySet()) {
            String name = names.getOrDefault(entry.getKey(), String.valueOf(entry.getKey()));
            if (entry.getValue() instanceof Map) {
                children.put(childIndex(name), (Map<Integer, Object>) entry.getValue());
            } else {
                node.props.put(name, entry.getValue());
            }
        }
        for (Map<Integer, Object> child : children.values()) {
            node.children.add(node(child, names));
        }
        return node;
    }

    private static int childIndex(String name) {
        int at = name.lastIndexOf("__");
        try {
            return Integer.parseInt(name.substring(at + 2));
        } catch (NumberFormatException | IndexOutOfBoundsException error) {
            return Integer.MAX_VALUE;
        }
    }

    // --- What is on the screen ----------------------------------------------------------------

    /** Visible (itself and its parents), opaque at all, of some size, inside its parents' clip. */
    private static void collect(Node view, String window, float originX, float originY, int[] clip,
                                List<Visible> out) {
        if (number(view, "misc:visibility", 0) != 0 || number(view, "drawing:alpha", 1) <= 0) {
            return;
        }
        float left = originX + number(view, "layout:left", 0) + number(view, "drawing:translationX", 0);
        float top = originY + number(view, "layout:top", 0) + number(view, "drawing:translationY", 0);
        float width = number(view, "layout:right", 0) - number(view, "layout:left", 0);
        float height = number(view, "layout:bottom", 0) - number(view, "layout:top", 0);
        int[] box = {Math.max(clip[0], Math.round(left)), Math.max(clip[1], Math.round(top)),
                     Math.min(clip[2], Math.round(left + width)), Math.min(clip[3], Math.round(top + height))};
        if (box[2] <= box[0] || box[3] <= box[1]) {
            return;
        }
        String className = String.valueOf(view.props.getOrDefault("meta:__name__", ""));
        Object id = view.props.get("id");
        out.add(new Visible(window, className, id == null || "NO_ID".equals(id) ? "" : String.valueOf(id),
                box[0], box[1], box[2], box[3], flag(view, "misc:clickable"), flag(view, "misc:enabled"),
                flag(view, "focus:isFocusable")));
        boolean clips = !Boolean.FALSE.equals(view.props.get("drawing:clipChildren"));
        int[] childClip = clips ? box : clip;
        float childX = left - number(view, "scrolling:scrollX", 0);
        float childY = top - number(view, "scrolling:scrollY", 0);
        for (Node child : view.children) {
            collect(child, window, childX, childY, childClip, out);
        }
    }

    private static float number(Node view, String name, float fallback) {
        Object value = view.props.get(name);
        return value instanceof Number ? ((Number) value).floatValue() : fallback;
    }

    private static boolean flag(Node view, String name) {
        return Boolean.TRUE.equals(view.props.get(name));
    }
}
