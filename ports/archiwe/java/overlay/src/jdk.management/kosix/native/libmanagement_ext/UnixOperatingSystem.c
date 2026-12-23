/*
 * Copyright (c) 2026, KosixOS contributors. All rights reserved.
 * DO NOT ALTER OR REMOVE COPYRIGHT NOTICES OR THIS FILE HEADER.
 *
 * This code is free software; you can redistribute it and/or modify it
 * under the terms of the GNU General Public License version 2 only, as
 * published by the Free Software Foundation.  Oracle designates this
 * particular file as subject to the "Classpath" exception as provided
 * by Oracle in the LICENSE file that accompanied this code.
 *
 * This code is distributed in the hope that it will be useful, but WITHOUT
 * ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
 * FITNESS FOR A PARTICULAR PURPOSE.  See the GNU General Public License
 * version 2 for more details (a copy is included in the LICENSE file that
 * accompanied this code).
 *
 * You should have received a copy of the GNU General Public License version
 * 2 along with this work; if not, write to the Free Software Foundation,
 * Inc., 51 Franklin St, Fifth Floor, Boston, MA 02110-1301 USA.
 *
 * Please contact Oracle, 500 Oracle Parkway, Redwood Shores, CA 94065 USA
 * or visit www.oracle.com if you need additional information or have any
 * questions.
 */

#include <jni.h>
#include <kosix/sys.h>
#include <pthread.h>
#include <time.h>
#include <unistd.h>

#include "com_sun_management_internal_OperatingSystemImpl.h"

/*
 * CPU load for KosixOS. The kernel's process table reports the CPU time of
 * every process (kx_proc_info.cpu_ns); the load is the growth of that time
 * between two calls divided by the elapsed time of all processors.
 */

struct sample {
    uint64_t wall_ns;
    uint64_t system_ns;
    uint64_t process_ns;
};

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static struct sample last;

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t) ts.tv_sec * 1000000000ULL + (uint64_t) ts.tv_nsec;
}

static void take_sample(struct sample *s) {
    struct kx_proc_info info;
    long self = kx_pid();
    long cursor = 0;
    s->system_ns = 0;
    s->process_ns = 0;
    while ((cursor = kx_proc_info(cursor, &info)) != 0) {
        s->system_ns += info.cpu_ns;
        if ((long) info.pid == self) {
            s->process_ns = info.cpu_ns;
        }
    }
    s->wall_ns = now_ns();
}

static double load(uint64_t used, uint64_t wall) {
    long cpus = sysconf(_SC_NPROCESSORS_ONLN);
    if (wall == 0 || cpus <= 0) {
        return -1.0;
    }
    double value = (double) used / ((double) wall * (double) cpus);
    return value < 0.0 ? 0.0 : (value > 1.0 ? 1.0 : value);
}

static double sample_load(int process) {
    struct sample now;
    double result = -1.0;
    pthread_mutex_lock(&lock);
    take_sample(&now);
    if (last.wall_ns != 0 && now.wall_ns > last.wall_ns) {
        uint64_t used = process ? now.process_ns - last.process_ns
                                : now.system_ns - last.system_ns;
        result = load(used, now.wall_ns - last.wall_ns);
    }
    last = now;
    pthread_mutex_unlock(&lock);
    return result;
}

JNIEXPORT jdouble JNICALL
Java_com_sun_management_internal_OperatingSystemImpl_getCpuLoad0
(JNIEnv *env, jobject dummy)
{
    return sample_load(0);
}

JNIEXPORT jdouble JNICALL
Java_com_sun_management_internal_OperatingSystemImpl_getProcessCpuLoad0
(JNIEnv *env, jobject dummy)
{
    return sample_load(1);
}

JNIEXPORT jdouble JNICALL
Java_com_sun_management_internal_OperatingSystemImpl_getSingleCpuLoad0
(JNIEnv *env, jobject mbean, jint cpu_number)
{
    return -1.0;
}

JNIEXPORT jlong JNICALL
Java_com_sun_management_internal_OperatingSystemImpl_getHostTotalCpuTicks0
(JNIEnv *env, jobject mbean)
{
    return -1;
}

JNIEXPORT jint JNICALL
Java_com_sun_management_internal_OperatingSystemImpl_getHostConfiguredCpuCount0
(JNIEnv *env, jobject mbean)
{
    return (jint) sysconf(_SC_NPROCESSORS_CONF);
}

JNIEXPORT jint JNICALL
Java_com_sun_management_internal_OperatingSystemImpl_getHostOnlineCpuCount0
(JNIEnv *env, jobject mbean)
{
    return (jint) sysconf(_SC_NPROCESSORS_ONLN);
}
