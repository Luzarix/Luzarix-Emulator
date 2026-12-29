// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/*
 * Guest side of the memory check (stage B1): the only program of a tiny initramfs.
 *
 * Loads the modules of /modules in the order of their names, then twice fills LUZFILL MiB (kernel command
 * line) with a pattern, reads it back and frees it, with LUZWAIT seconds after each step for the host to look.
 * Prints one line "LUZ <mark> key=value ..." per step for memory_check.py and powers off.
 *
 * Build (Linux, static): gcc -static -O2 -o init init.c
 */
#include <dirent.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

#define PAGE 4096

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_BOOTTIME, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static long option(const char *name, long otherwise) {
    static char line[4096];
    FILE *file = fopen("/proc/cmdline", "r");
    char *at = NULL;
    if (file && fgets(line, sizeof line, file))
        at = strstr(line, name);
    if (file)
        fclose(file);
    return at ? atol(at + strlen(name)) : otherwise;
}

static long free_mib(void) {
    char line[256];
    long kib = 0;
    FILE *file = fopen("/proc/meminfo", "r");
    while (file && fgets(line, sizeof line, file))
        if (sscanf(line, "MemFree: %ld", &kib) == 1)
            break;
    if (file)
        fclose(file);
    return kib / 1024;
}

static int load(const struct dirent *entry) {
    char path[512];
    if (!strstr(entry->d_name, ".ko"))
        return 0;
    snprintf(path, sizeof path, "/modules/%s", entry->d_name);
    int fd = open(path, O_RDONLY);
    long result = syscall(SYS_finit_module, fd, "", 0);
    printf("LUZ module name=%s result=%ld\n", entry->d_name, result);
    close(fd);
    return 0;
}

static void mark(const char *name, double ms, long bad) {
    printf("LUZ %s ms=%.0f free=%ld bad=%ld\n", name, ms, free_mib(), bad);
    fflush(stdout);
}

int main(void) {
    struct dirent **names;
    double booted = now();
    mount("proc", "/proc", "proc", 0, NULL);
    mount("sysfs", "/sys", "sysfs", 0, NULL);
    mark("booted", booted, 0);
    int count = scandir("/modules", &names, NULL, alphasort);
    for (int i = 0; i < count; i++)
        load(names[i]);

    size_t pages = (size_t)option("LUZFILL=", 600) << 8;
    unsigned wait = (unsigned)option("LUZWAIT=", 40);
    sleep(3);
    mark("start", 0, 0);
    for (uint64_t round = 1; round <= 2; round++) {
        char *memory = mmap(NULL, pages * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        double begin = now();
        for (size_t i = 0; i < pages; i++)
            *(uint64_t *)(memory + i * PAGE) = i * 31 + round;
        mark(round == 1 ? "filled" : "filled-again", now() - begin, 0);
        sleep(wait);
        long bad = 0;
        begin = now();
        for (size_t i = 0; i < pages; i++)
            bad += *(uint64_t *)(memory + i * PAGE) != i * 31 + round || *(uint64_t *)(memory + i * PAGE + 8) != 0;
        mark(round == 1 ? "read" : "read-again", now() - begin, bad);
        munmap(memory, pages * PAGE);
        sleep(wait);
        mark(round == 1 ? "freed" : "freed-again", 0, 0);
        sleep(1);
    }
    puts("LUZ done");
    fflush(stdout);
    sync();
    reboot(RB_POWER_OFF);
    return 0;
}
