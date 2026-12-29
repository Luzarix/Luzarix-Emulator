// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/*
 * Guest side of the Hyper-V enlightenment check (WU-A4-02): the only program of a tiny initramfs.
 *
 * Prints what the kernel chose (clocksource, clock event device, Hyper-V interrupt counters),
 * idles for LUZIDLE seconds (kernel command line), prints the counters again and powers off.
 * Every block is framed by LUZ-BEGIN-<tag> / LUZ-END-<tag> lines for hyperv_check.py.
 *
 * Build (Linux, static): gcc -static -O2 -o init init.c
 */
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <time.h>
#include <unistd.h>

static char buf[1 << 20];

static size_t slurp(const char *path) {
    int fd = open(path, O_RDONLY);
    size_t len = 0;
    if (fd < 0)
        return 0;
    for (;;) {
        ssize_t n = read(fd, buf + len, sizeof(buf) - 1 - len);
        if (n <= 0)
            break;
        len += (size_t)n;
    }
    close(fd);
    buf[len] = 0;
    return len;
}

/* Prints the lines of `path` that contain one of `needles` (all lines when needles is NULL). */
static void show(const char *tag, const char *path, const char *const *needles) {
    printf("LUZ-BEGIN-%s\n", tag);
    if (!slurp(path)) {
        printf("(missing %s)\n", path);
    } else {
        char *line = buf;
        while (line && *line) {
            char *next = strchr(line, '\n');
            if (next)
                *next++ = 0;
            int keep = needles == NULL;
            for (const char *const *n = needles; n && *n && !keep; n++)
                keep = strstr(line, *n) != NULL;
            if (keep)
                printf("%s\n", line);
            line = next;
        }
    }
    printf("LUZ-END-%s\n", tag);
    fflush(stdout);
}

static void counters(const char *phase) {
    static const char *const irqs[] = {"CPU0", "LOC", "HVS", "HYP", "CAL", "TLB", NULL};
    char tag[64];
    struct timespec mono, real;
    clock_gettime(CLOCK_MONOTONIC, &mono);
    clock_gettime(CLOCK_REALTIME, &real);
    printf("LUZ-TIME-%s mono=%lld.%09ld real=%lld.%09ld\n", phase, (long long)mono.tv_sec,
           mono.tv_nsec, (long long)real.tv_sec, real.tv_nsec);
    snprintf(tag, sizeof(tag), "IRQ-%s", phase);
    show(tag, "/proc/interrupts", irqs);
}

int main(void) {
    static const char *const events[] = {"Clock Event Device:", " mode:", NULL};
    const char *idle_env = getenv("LUZIDLE");
    int idle = idle_env ? atoi(idle_env) : 30;

    mount("proc", "/proc", "proc", 0, NULL);
    mount("sysfs", "/sys", "sysfs", 0, NULL);
    int console = open("/dev/console", O_WRONLY);
    if (console >= 0) {
        dup2(console, 1);
        dup2(console, 2);
    }

    show("CLOCKSOURCE", "/sys/devices/system/clocksource/clocksource0/current_clocksource", NULL);
    show("AVAILABLE", "/sys/devices/system/clocksource/clocksource0/available_clocksource", NULL);
    show("CLOCKEVENT", "/sys/devices/system/clockevents/clockevent0/current_device", NULL);
    show("TIMERS", "/proc/timer_list", events);
    counters("START");
    printf("LUZ-IDLE-BEGIN %d\n", idle);
    fflush(stdout);
    sleep(idle);
    printf("LUZ-IDLE-END\n");
    counters("END");
    printf("LUZ-DONE\n");
    fflush(stdout);
    sync();
    reboot(RB_POWER_OFF);
    reboot(RB_AUTOBOOT);
    return 0;
}
