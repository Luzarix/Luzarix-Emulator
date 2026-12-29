// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package luzarix.ui;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.UiAutomation;
import android.graphics.Rect;
import android.net.Credentials;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Xml;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import org.xmlpull.v1.XmlSerializer;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.StringWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.atomic.AtomicLong;

/**
 * The UI tree of the screen on demand, fast: one UiAutomation connection kept open (no new VM and no
 * idle wait per request, as `uiautomator dump` does), answered on the abstract local socket
 * {@code @luzarix-ui}. The XML is that of `uiautomator dump` (same nodes and attributes), so its
 * readers stay as they are.
 *
 * Started by luzarix-agentd (`ui` client, `ui.tree` operation) with
 * {@code CLASSPATH=/product/framework/luzarix-ui.jar app_process /system/bin luzarix.ui.UiServer};
 * one at a time (the socket name and UiAutomation allow one). It leaves after {@link #IDLE_MS} without
 * requests, so apps do not see an accessibility client while nothing automates the device.
 *
 * Request: one line, {@code dump [windows|all] [since=<generation>] [idle=<ms>]} or {@code ping}.
 * {@code windows}: every window (system bars, dialogs, keyboard, popups), not only the active one;
 * {@code all}: every window plus the Views the view system draws but accessibility does not show
 * ({@link ViewLayer}; added as nodes with {@code source="views"}, without texts).
 * Answer: {@code OK gen=<n> ms=<t> bytes=<b>} and the XML, {@code UNCHANGED gen=<n>}, or
 * {@code ERR <message>}; then the socket closes. The generation counts the window and content changes
 * Android reported, so a reader asks again only when the screen changed.
 */
public final class UiServer {
    static final String SOCKET = "luzarix-ui";
    static final long IDLE_MS = 60_000;
    static final int REQUEST_LIMIT = 256;
    // root, system, shell: who may ask (the agent, and adb shell through the agent's client).
    static final int[] TRUSTED_UIDS = {0, 1000, 2000};
    // UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES: the user's own services keep running.
    static final int CONNECT_FLAGS = 1;

    private final UiAutomation automation;
    private final AtomicLong generation = new AtomicLong();
    private volatile long lastRequest = SystemClock.uptimeMillis();

    private UiServer(UiAutomation automation) {
        this.automation = automation;
    }

    public static void main(String[] args) throws Exception {
        LocalServerSocket server;
        try {
            server = new LocalServerSocket(SOCKET);
        } catch (IOException taken) {
            System.err.println("luzarix-ui: already running");
            return;
        }
        // Android's accessibility client posts to the main looper: the process needs one, and it must run.
        Looper.prepareMainLooper();
        HandlerThread thread = new HandlerThread("luzarix-ui");
        thread.start();
        UiServer ui = new UiServer(connect(thread.getLooper()));
        ui.configure();
        Thread serving = new Thread(() -> {
            try {
                ui.serve(server);
            } catch (IOException error) {
                System.err.println("luzarix-ui: " + error);
                System.exit(1);
            }
        }, "luzarix-ui-serve");
        serving.start();
        Looper.loop();
    }

    // --- UiAutomation ---------------------------------------------------------------------------

    /** A UiAutomation over a UiAutomationConnection, as the uiautomator tool builds it (hidden API). */
    static UiAutomation connect(Looper looper) throws Exception {
        Class<?> connectionClass = Class.forName("android.app.UiAutomationConnection");
        Object connection = connectionClass.getDeclaredConstructor().newInstance();
        UiAutomation automation = null;
        for (Constructor<?> constructor : UiAutomation.class.getDeclaredConstructors()) {
            Class<?>[] types = constructor.getParameterTypes();
            if (types.length == 2 && types[0] == Looper.class && types[1].isInstance(connection)) {
                constructor.setAccessible(true);
                automation = (UiAutomation) constructor.newInstance(looper, connection);
            }
        }
        if (automation == null) {
            throw new IllegalStateException("no UiAutomation(Looper, IUiAutomationConnection) on this Android");
        }
        Method connectWithFlags = null;
        for (Method method : UiAutomation.class.getDeclaredMethods()) {
            if (method.getName().equals("connect") && method.getParameterCount() == 1
                    && method.getParameterTypes()[0] == int.class) {
                connectWithFlags = method;
            }
        }
        if (connectWithFlags == null) {
            throw new IllegalStateException("no UiAutomation.connect(int) on this Android");
        }
        connectWithFlags.setAccessible(true);
        connectWithFlags.invoke(automation, CONNECT_FLAGS);
        return automation;
    }

    /** Views not important for accessibility and their ids too, as `uiautomator dump` sees them. */
    private void configure() {
        AccessibilityServiceInfo info = automation.getServiceInfo();
        info.flags |= AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS
                | AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS
                | AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS;
        automation.setServiceInfo(info);
        automation.setOnAccessibilityEventListener(this::onEvent);
    }

    private void onEvent(AccessibilityEvent event) {
        switch (event.getEventType()) {
            case AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED:
            case AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED:
            case AccessibilityEvent.TYPE_WINDOWS_CHANGED:
            case AccessibilityEvent.TYPE_VIEW_SCROLLED:
            case AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED:
            case AccessibilityEvent.TYPE_VIEW_SELECTED:
                generation.incrementAndGet();
                break;
            default:
                break;
        }
    }

    // --- Serving --------------------------------------------------------------------------------

    private void serve(LocalServerSocket server) throws IOException {
        Thread idle = new Thread(this::leaveWhenIdle, "luzarix-ui-idle");
        idle.setDaemon(true);
        idle.start();
        while (true) {
            try (LocalSocket socket = server.accept()) {
                handle(socket);
            } catch (IOException | RuntimeException error) {
                System.err.println("luzarix-ui: " + error);
            }
        }
    }

    private void leaveWhenIdle() {
        while (true) {
            SystemClock.sleep(5_000);
            if (SystemClock.uptimeMillis() - lastRequest > IDLE_MS) {
                try {
                    Method disconnect = UiAutomation.class.getDeclaredMethod("disconnect");
                    disconnect.setAccessible(true);
                    disconnect.invoke(automation);
                } catch (ReflectiveOperationException ignored) {
                    // The process exit drops the connection as well.
                }
                System.exit(0);
            }
        }
    }

    private void handle(LocalSocket socket) throws IOException {
        OutputStream out = socket.getOutputStream();
        Credentials peer = socket.getPeerCredentials();
        if (!trusted(peer.getUid())) {
            out.write(("ERR uid " + peer.getUid() + " may not ask\n").getBytes(StandardCharsets.UTF_8));
            return;
        }
        String request = readLine(socket.getInputStream());
        lastRequest = SystemClock.uptimeMillis();
        String[] words = request.trim().split("\\s+");
        if (words[0].equals("ping")) {
            out.write(("OK gen=" + generation.get() + "\n").getBytes(StandardCharsets.UTF_8));
            return;
        }
        if (!words[0].equals("dump")) {
            out.write(("ERR unknown request " + words[0] + "\n").getBytes(StandardCharsets.UTF_8));
            return;
        }
        boolean windows = false;
        boolean views = false;
        long since = -1;
        long idleMs = 0;
        for (int i = 1; i < words.length; i++) {
            if (words[i].equals("windows")) {
                windows = true;
            } else if (words[i].equals("all")) {
                windows = true;
                views = true;
            } else if (words[i].startsWith("since=")) {
                since = Long.parseLong(words[i].substring(6));
            } else if (words[i].startsWith("idle=")) {
                idleMs = Math.min(Long.parseLong(words[i].substring(5)), 5_000);
            }
        }
        long started = SystemClock.uptimeMillis();
        if (idleMs > 0) {
            try {
                automation.waitForIdle(idleMs, 5_000);
            } catch (java.util.concurrent.TimeoutException ignored) {
                // Dump what is there.
            }
        }
        long current = generation.get();
        if (since == current) {
            out.write(("UNCHANGED gen=" + current + "\n").getBytes(StandardCharsets.UTF_8));
            return;
        }
        byte[] xml = dump(windows, views).getBytes(StandardCharsets.UTF_8);
        long took = SystemClock.uptimeMillis() - started;
        out.write(("OK gen=" + current + " ms=" + took + " bytes=" + xml.length + "\n").getBytes(StandardCharsets.UTF_8));
        out.write(xml);
    }

    static boolean trusted(int uid) {
        for (int allowed : TRUSTED_UIDS) {
            if (uid == allowed) {
                return true;
            }
        }
        return false;
    }

    static String readLine(InputStream in) throws IOException {
        StringBuilder line = new StringBuilder();
        int c;
        while ((c = in.read()) != -1 && c != '\n') {
            if (line.length() >= REQUEST_LIMIT) {
                throw new IOException("request too long");
            }
            line.append((char) c);
        }
        return line.toString();
    }

    // --- The XML of `uiautomator dump` ----------------------------------------------------------

    private String dump(boolean allWindows, boolean views) throws IOException {
        Set<String> seen = new HashSet<>();
        StringWriter writer = new StringWriter();
        XmlSerializer xml = Xml.newSerializer();
        xml.setOutput(writer);
        xml.startDocument("UTF-8", true);
        xml.startTag("", "hierarchy");
        xml.attribute("", "rotation", Integer.toString(rotation()));
        if (allWindows) {
            List<AccessibilityWindowInfo> windows = automation.getWindows();
            for (AccessibilityWindowInfo window : windows) {
                AccessibilityNodeInfo root = window.getRoot();
                if (root != null) {
                    node(xml, root, 0, seen);
                }
            }
        } else {
            AccessibilityNodeInfo root = activeRoot();
            if (root != null) {
                node(xml, root, 0, seen);
            }
        }
        if (views) {
            viewOnly(xml, seen);
        }
        xml.endTag("", "hierarchy");
        xml.endDocument();
        return writer.toString();
    }

    private AccessibilityNodeInfo activeRoot() {
        for (int attempt = 0; attempt < 20; attempt++) {
            AccessibilityNodeInfo root = automation.getRootInActiveWindow();
            if (root != null) {
                return root;
            }
            SystemClock.sleep(25);
        }
        return null;
    }

    /** The Views accessibility did not show (no node with their bounds), one group per window. */
    private static void viewOnly(XmlSerializer xml, Set<String> seen) throws IOException {
        int[] size = screenSize();
        Map<String, List<ViewLayer.Visible>> byWindow = new LinkedHashMap<>();
        for (ViewLayer.Visible view : ViewLayer.visible(size[0], size[1])) {
            if (!seen.contains(view.bounds())) {
                byWindow.computeIfAbsent(view.window, w -> new ArrayList<>()).add(view);
            }
        }
        int group = 0;
        for (Map.Entry<String, List<ViewLayer.Visible>> window : byWindow.entrySet()) {
            String name = window.getKey();
            String pkg = name.contains("/") ? name.substring(0, name.indexOf('/')) : "";
            xml.startTag("", "node");
            attributes(xml, group++, "", "", "luzarix.ViewLayer", pkg, name, false, false, true,
                    "[0,0][" + size[0] + "," + size[1] + "]");
            xml.attribute("", "source", "views");
            int index = 0;
            for (ViewLayer.Visible view : window.getValue()) {
                xml.startTag("", "node");
                attributes(xml, index++, "", view.id, view.className, pkg, "", view.clickable, view.focusable,
                        view.enabled, view.bounds());
                xml.attribute("", "source", "views");
                xml.endTag("", "node");
            }
            xml.endTag("", "node");
        }
    }

    /** The attributes of `uiautomator dump` for a node known only from the view system. */
    private static void attributes(XmlSerializer xml, int index, String text, String id, String className,
                                   String pkg, String description, boolean clickable, boolean focusable,
                                   boolean enabled, String bounds) throws IOException {
        xml.attribute("", "index", Integer.toString(index));
        xml.attribute("", "text", text);
        xml.attribute("", "resource-id", id);
        xml.attribute("", "class", className);
        xml.attribute("", "package", pkg);
        xml.attribute("", "content-desc", description);
        xml.attribute("", "checkable", "false");
        xml.attribute("", "checked", "false");
        xml.attribute("", "clickable", Boolean.toString(clickable));
        xml.attribute("", "enabled", Boolean.toString(enabled));
        xml.attribute("", "focusable", Boolean.toString(focusable));
        xml.attribute("", "focused", "false");
        xml.attribute("", "scrollable", "false");
        xml.attribute("", "long-clickable", "false");
        xml.attribute("", "password", "false");
        xml.attribute("", "selected", "false");
        xml.attribute("", "bounds", bounds);
    }

    private static void node(XmlSerializer xml, AccessibilityNodeInfo node, int index, Set<String> seen)
            throws IOException {
        xml.startTag("", "node");
        xml.attribute("", "index", Integer.toString(index));
        xml.attribute("", "text", clean(node.getText()));
        xml.attribute("", "resource-id", clean(node.getViewIdResourceName()));
        xml.attribute("", "class", clean(node.getClassName()));
        xml.attribute("", "package", clean(node.getPackageName()));
        xml.attribute("", "content-desc", clean(node.getContentDescription()));
        xml.attribute("", "checkable", Boolean.toString(node.isCheckable()));
        xml.attribute("", "checked", Boolean.toString(node.isChecked()));
        xml.attribute("", "clickable", Boolean.toString(node.isClickable()));
        xml.attribute("", "enabled", Boolean.toString(node.isEnabled()));
        xml.attribute("", "focusable", Boolean.toString(node.isFocusable()));
        xml.attribute("", "focused", Boolean.toString(node.isFocused()));
        xml.attribute("", "scrollable", Boolean.toString(node.isScrollable()));
        xml.attribute("", "long-clickable", Boolean.toString(node.isLongClickable()));
        xml.attribute("", "password", Boolean.toString(node.isPassword()));
        xml.attribute("", "selected", Boolean.toString(node.isSelected()));
        Rect bounds = new Rect();
        node.getBoundsInScreen(bounds);
        String box = "[" + bounds.left + "," + bounds.top + "][" + bounds.right + "," + bounds.bottom + "]";
        seen.add(box);
        xml.attribute("", "bounds", box);
        xml.attribute("", "drawing-order", Integer.toString(node.getDrawingOrder()));
        xml.attribute("", "hint", clean(node.getHintText()));
        int count = node.getChildCount();
        for (int i = 0; i < count; i++) {
            AccessibilityNodeInfo child = node.getChild(i);
            if (child != null && child.isVisibleToUser()) {
                node(xml, child, i, seen);
            }
        }
        xml.endTag("", "node");
    }

    /** Text without the characters XML 1.0 cannot carry (as uiautomator strips them). */
    static String clean(CharSequence text) {
        if (text == null) {
            return "";
        }
        StringBuilder out = new StringBuilder(text.length());
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            boolean allowed = c == 0x9 || c == 0xA || c == 0xD || (c >= 0x20 && c <= 0xD7FF)
                    || (c >= 0xE000 && c <= 0xFFFD);
            if (Character.isHighSurrogate(c) && i + 1 < text.length() && Character.isLowSurrogate(text.charAt(i + 1))) {
                out.append(c).append(text.charAt(++i));
            } else if (allowed) {
                out.append(c);
            }
        }
        return out.toString();
    }

    /** The default display's real size in pixels (720 x 1280 when the hidden display API is not there). */
    static int[] screenSize() {
        try {
            Class<?> global = Class.forName("android.hardware.display.DisplayManagerGlobal");
            Object instance = global.getMethod("getInstance").invoke(null);
            Object display = global.getMethod("getRealDisplay", int.class).invoke(instance, 0);
            android.graphics.Point size = new android.graphics.Point();
            display.getClass().getMethod("getRealSize", android.graphics.Point.class).invoke(display, size);
            return new int[] {size.x, size.y};
        } catch (ReflectiveOperationException | RuntimeException error) {
            return new int[] {720, 1280};
        }
    }

    /** The default display's rotation (0-3), 0 when the hidden display API is not there. */
    static int rotation() {
        try {
            Class<?> global = Class.forName("android.hardware.display.DisplayManagerGlobal");
            Object instance = global.getMethod("getInstance").invoke(null);
            Object display = global.getMethod("getRealDisplay", int.class).invoke(instance, 0);
            return (Integer) display.getClass().getMethod("getRotation").invoke(display);
        } catch (ReflectiveOperationException | RuntimeException error) {
            return 0;
        }
    }
}
