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

#include "jni.h"
#include "jni_util.h"
#include "java_lang_ProcessHandleImpl.h"
#include "java_lang_ProcessHandleImpl_Info.h"

#include "ProcessHandleImpl_unix.h"

#include <kosix/sys.h>
#include <string.h>
#include <time.h>

/*
 * ProcessHandleImpl for KosixOS. Process data comes from the kernel's
 * process table (kx_proc_info); see ProcessHandleImpl_unix.c for the
 * shared parts. The kernel keeps only the 15 character process name,
 * not the command line of other processes.
 */

static jlong bootTime_ms;

void os_initNative(JNIEnv *env, jclass clazz) {
    struct kx_sysinfo info;
    struct timespec now;
    memset(&info, 0, sizeof(info));
    kx_sysinfo(&info);
    clock_gettime(CLOCK_REALTIME, &now);
    jlong now_ms = (jlong) now.tv_sec * 1000 + now.tv_nsec / 1000000;
    bootTime_ms = now_ms - (jlong) (info.uptime_ns / 1000000);
}

static int find_process(pid_t pid, struct kx_proc_info *out) {
    long cursor = 0;
    do {
        cursor = kx_proc_info(cursor, out);
        if (cursor != 0 && (pid_t) out->pid == pid) {
            return out->state != KX_PROC_ZOMBIE;
        }
    } while (cursor != 0);
    return 0;
}

static jlong start_time_ms(const struct kx_proc_info *info) {
    return bootTime_ms + (jlong) (info->started_ns / 1000000);
}

jint os_getChildren(JNIEnv *env, jlong jpid, jlongArray jarray,
                    jlongArray jparentArray, jlongArray jstimesArray) {
    pid_t pid = (pid_t) jpid;
    jsize arraySize = (*env)->GetArrayLength(env, jarray);
    JNU_CHECK_EXCEPTION_RETURN(env, -1);
    if (jparentArray != NULL) {
        jsize size = (*env)->GetArrayLength(env, jparentArray);
        JNU_CHECK_EXCEPTION_RETURN(env, -1);
        if (size != arraySize) {
            JNU_ThrowIllegalArgumentException(env, "array sizes not equal");
            return 0;
        }
    }
    if (jstimesArray != NULL) {
        jsize size = (*env)->GetArrayLength(env, jstimesArray);
        JNU_CHECK_EXCEPTION_RETURN(env, -1);
        if (size != arraySize) {
            JNU_ThrowIllegalArgumentException(env, "array sizes not equal");
            return 0;
        }
    }

    jlong *pids = (*env)->GetLongArrayElements(env, jarray, NULL);
    if (pids == NULL) {
        return -1;
    }
    jlong *ppids = NULL;
    jlong *stimes = NULL;
    if (jparentArray != NULL) {
        ppids = (*env)->GetLongArrayElements(env, jparentArray, NULL);
    }
    if (jstimesArray != NULL) {
        stimes = (*env)->GetLongArrayElements(env, jstimesArray, NULL);
    }

    jsize count = 0;
    if ((jparentArray == NULL || ppids != NULL) && (jstimesArray == NULL || stimes != NULL)) {
        struct kx_proc_info info;
        long cursor = 0;
        while ((cursor = kx_proc_info(cursor, &info)) != 0) {
            if (info.state == KX_PROC_ZOMBIE || info.pid == 0) {
                continue;
            }
            if (pid != 0 && (pid_t) info.parent != pid) {
                continue;
            }
            if (count < arraySize) {
                pids[count] = (jlong) info.pid;
                if (ppids != NULL) {
                    ppids[count] = (jlong) info.parent;
                }
                if (stimes != NULL) {
                    stimes[count] = start_time_ms(&info);
                }
            }
            count++;
        }
    }

    if (ppids != NULL) {
        (*env)->ReleaseLongArrayElements(env, jparentArray, ppids, 0);
    }
    if (stimes != NULL) {
        (*env)->ReleaseLongArrayElements(env, jstimesArray, stimes, 0);
    }
    (*env)->ReleaseLongArrayElements(env, jarray, pids, 0);
    return count;
}

pid_t os_getParentPidAndTimings(JNIEnv *env, pid_t pid,
                                jlong *totalTime, jlong *startTime) {
    struct kx_proc_info info;
    if (!find_process(pid, &info)) {
        return -1;
    }
    *totalTime = (jlong) info.cpu_ns;
    *startTime = start_time_ms(&info);
    return (pid_t) info.parent;
}

void os_getCmdlineAndUserInfo(JNIEnv *env, jobject jinfo, pid_t pid) {
    struct kx_proc_info info;
    if (!find_process(pid, &info)) {
        return;
    }
    unix_getUserInfo(env, jinfo, (uid_t) info.uid);
    JNU_CHECK_EXCEPTION(env);

    char name[sizeof(info.name) + 1];
    memcpy(name, info.name, sizeof(info.name));
    name[sizeof(info.name)] = '\0';
    jstring cmd = JNU_NewStringPlatform(env, name);
    CHECK_NULL(cmd);
    (*env)->SetObjectField(env, jinfo, ProcessHandleImpl_Info_commandID, cmd);
}
