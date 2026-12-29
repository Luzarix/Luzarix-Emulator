// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package luzarix.probe;

import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.BatteryManager;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;

import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * What an app sees of the board's signals (stage A5 acceptance): run by `app_process` from ADB.
 *
 *   CLASSPATH=/data/local/tmp/signal-probe.dex app_process /system/bin luzarix.probe.SignalProbe sensors 5 20000
 *   CLASSPATH=/data/local/tmp/signal-probe.dex app_process /system/bin luzarix.probe.SignalProbe battery
 *
 * `sensors SECONDS PERIOD_US` listens like an app to every motion and environment sensor (the
 * hardware ones and Android's fused virtual ones) and prints one JSON object per sensor: events,
 * rate, mean and spread per axis, distinct samples, last values. `battery` prints the BatteryManager
 * properties (and the sticky battery broadcast when the process gets it).
 */
public final class SignalProbe {
    private static final int[] TYPES = {
        Sensor.TYPE_ACCELEROMETER, Sensor.TYPE_GYROSCOPE, Sensor.TYPE_MAGNETIC_FIELD,
        Sensor.TYPE_ACCELEROMETER_UNCALIBRATED, Sensor.TYPE_GYROSCOPE_UNCALIBRATED,
        Sensor.TYPE_MAGNETIC_FIELD_UNCALIBRATED, Sensor.TYPE_GRAVITY, Sensor.TYPE_LINEAR_ACCELERATION,
        Sensor.TYPE_ROTATION_VECTOR, Sensor.TYPE_GAME_ROTATION_VECTOR, Sensor.TYPE_LIGHT, Sensor.TYPE_PRESSURE,
        Sensor.TYPE_AMBIENT_TEMPERATURE, Sensor.TYPE_RELATIVE_HUMIDITY, Sensor.TYPE_PROXIMITY,
    };

    /** The shell's package for the services that check the caller (as scrcpy does). */
    private static final class ShellContext extends ContextWrapper {
        ShellContext(Context base) {
            super(base);
        }

        @Override
        public String getPackageName() {
            return "com.android.shell";
        }

        @Override
        public String getOpPackageName() {
            return "com.android.shell";
        }

        @Override
        public Context getApplicationContext() {
            return this;
        }
    }

    private static final class Stats implements SensorEventListener {
        final Sensor sensor;
        final List<float[]> values = new ArrayList<>();
        long first = -1;
        long last = -1;

        Stats(Sensor sensor) {
            this.sensor = sensor;
        }

        @Override
        public synchronized void onSensorChanged(SensorEvent event) {
            if (first < 0) {
                first = event.timestamp;
            }
            last = event.timestamp;
            values.add(event.values.clone());
        }

        @Override
        public void onAccuracyChanged(Sensor sensor, int accuracy) {
        }

        synchronized String json() {
            int n = values.size();
            int axes = n == 0 ? 0 : Math.min(values.get(0).length, 3);
            double[] mean = new double[axes];
            double[] spread = new double[axes];
            Set<String> distinct = new HashSet<>();
            for (float[] v : values) {
                StringBuilder key = new StringBuilder();
                for (int i = 0; i < axes; i++) {
                    mean[i] += v[i] / n;
                    key.append(v[i]).append(',');
                }
                distinct.add(key.toString());
            }
            for (float[] v : values) {
                for (int i = 0; i < axes; i++) {
                    spread[i] += (v[i] - mean[i]) * (v[i] - mean[i]) / n;
                }
            }
            double seconds = (last - first) / 1e9;
            StringBuilder out = new StringBuilder();
            out.append(String.format(Locale.ROOT, "{\"type\": %d, \"name\": \"%s\", \"vendor\": \"%s\", \"events\": %d, "
                    + "\"rate_hz\": %.1f, \"distinct\": %d", sensor.getType(), sensor.getName(), sensor.getVendor(),
                    n, seconds > 0 ? (n - 1) / seconds : 0.0, distinct.size()));
            out.append(", \"mean\": ").append(array(mean)).append(", \"std\": ").append(sqrtArray(spread));
            if (n > 0) {
                float[] v = values.get(n - 1);
                double[] tail = new double[axes];
                for (int i = 0; i < axes; i++) {
                    tail[i] = v[i];
                }
                out.append(", \"last\": ").append(array(tail));
            }
            return out.append("}").toString();
        }
    }

    private static String array(double[] values) {
        StringBuilder out = new StringBuilder("[");
        for (int i = 0; i < values.length; i++) {
            out.append(i == 0 ? "" : ", ").append(String.format(Locale.ROOT, "%.4f", values[i]));
        }
        return out.append("]").toString();
    }

    private static String sqrtArray(double[] values) {
        double[] roots = new double[values.length];
        for (int i = 0; i < values.length; i++) {
            roots[i] = Math.sqrt(values[i]);
        }
        return array(roots);
    }

    private static Context context() throws Exception {
        Looper.prepareMainLooper();
        Class<?> threadClass = Class.forName("android.app.ActivityThread");
        Constructor<?> constructor = threadClass.getDeclaredConstructor();
        constructor.setAccessible(true);
        Object thread = constructor.newInstance();
        Field current = threadClass.getDeclaredField("sCurrentActivityThread");
        current.setAccessible(true);
        current.set(null, thread);
        Method system = threadClass.getDeclaredMethod("getSystemContext");
        system.setAccessible(true);
        return new ShellContext((Context) system.invoke(thread));
    }

    private static SensorManager sensorManager(Context context, Looper looper) throws Exception {
        Class<?> managerClass = Class.forName("android.hardware.SystemSensorManager");
        Constructor<?> constructor = managerClass.getDeclaredConstructor(Context.class, Looper.class);
        constructor.setAccessible(true);
        return (SensorManager) constructor.newInstance(context, looper);
    }

    private static void sensors(Context context, int seconds, int periodUs) throws Exception {
        HandlerThread thread = new HandlerThread("probe");
        thread.start();
        Handler handler = new Handler(thread.getLooper());
        SensorManager manager = sensorManager(context, thread.getLooper());
        List<Stats> all = new ArrayList<>();
        for (int type : TYPES) {
            Sensor sensor = manager.getDefaultSensor(type);
            if (sensor != null) {
                Stats stats = new Stats(sensor);
                manager.registerListener(stats, sensor, periodUs, handler);
                all.add(stats);
            }
        }
        Thread.sleep(seconds * 1000L);
        for (Stats stats : all) {
            manager.unregisterListener(stats);
        }
        StringBuilder out = new StringBuilder("[\n");
        for (int i = 0; i < all.size(); i++) {
            out.append(all.get(i).json()).append(i + 1 < all.size() ? ",\n" : "\n");
        }
        System.out.println(out.append("]"));
        thread.quitSafely();
    }

    private static void battery(Context context) {
        BatteryManager manager = (BatteryManager) context.getSystemService(Context.BATTERY_SERVICE);
        StringBuilder out = new StringBuilder(String.format(Locale.ROOT,
                "{\"capacity_prop\": %d, \"current_now_ua\": %d, \"charge_counter_uah\": %d, \"status_prop\": %d, "
                + "\"charging\": %b",
                manager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY),
                manager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CURRENT_NOW),
                manager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CHARGE_COUNTER),
                manager.getIntProperty(BatteryManager.BATTERY_PROPERTY_STATUS), manager.isCharging()));
        // The sticky broadcast needs an app's ActivityThread; a shell process may not get it.
        Intent sticky = context.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (sticky != null) {
            out.append(String.format(Locale.ROOT, ", \"level\": %d, \"plugged\": %d, \"voltage_mv\": %d, "
                    + "\"temperature_dc\": %d, \"technology\": \"%s\"",
                    sticky.getIntExtra(BatteryManager.EXTRA_LEVEL, -1), sticky.getIntExtra(BatteryManager.EXTRA_PLUGGED, -1),
                    sticky.getIntExtra(BatteryManager.EXTRA_VOLTAGE, -1),
                    sticky.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, -1),
                    sticky.getStringExtra(BatteryManager.EXTRA_TECHNOLOGY)));
        }
        System.out.println(out.append("}"));
    }

    public static void main(String[] args) throws Exception {
        Context context = context();
        String command = args.length > 0 ? args[0] : "sensors";
        if (command.equals("battery")) {
            battery(context);
        } else {
            sensors(context, args.length > 1 ? Integer.parseInt(args[1]) : 5,
                    args.length > 2 ? Integer.parseInt(args[2]) : 20000);
        }
        System.exit(0);
    }
}
