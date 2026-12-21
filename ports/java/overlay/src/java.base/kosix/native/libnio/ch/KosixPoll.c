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

#include <errno.h>
#include <poll.h>
#include <stdlib.h>

#include "jni.h"
#include "jni_util.h"

JNIEXPORT jint JNICALL
Java_sun_nio_ch_KosixPoll_poll(JNIEnv *env, jclass clazz, jintArray fds,
                               jintArray events, jintArray revents,
                               jint count, jint timeout)
{
    struct pollfd *pfd = calloc(count > 0 ? count : 1, sizeof(struct pollfd));
    jint *fd_values = calloc(count > 0 ? count : 1, sizeof(jint));
    jint *ev_values = calloc(count > 0 ? count : 1, sizeof(jint));
    if (pfd == NULL || fd_values == NULL || ev_values == NULL) {
        free(pfd);
        free(fd_values);
        free(ev_values);
        JNU_ThrowOutOfMemoryError(env, "poll");
        return -1;
    }
    (*env)->GetIntArrayRegion(env, fds, 0, count, fd_values);
    (*env)->GetIntArrayRegion(env, events, 0, count, ev_values);
    for (jint i = 0; i < count; i++) {
        pfd[i].fd = fd_values[i];
        pfd[i].events = (short) ev_values[i];
    }

    int n;
    do {
        n = poll(pfd, (nfds_t) count, timeout);
    } while (n < 0 && errno == EINTR && timeout < 0);

    if (n < 0) {
        n = (errno == EINTR) ? 0 : -1;
        if (n < 0) {
            JNU_ThrowIOExceptionWithLastError(env, "poll failed");
        }
    }
    if (n >= 0) {
        for (jint i = 0; i < count; i++) {
            fd_values[i] = pfd[i].revents;
        }
        (*env)->SetIntArrayRegion(env, revents, 0, count, fd_values);
    }
    free(pfd);
    free(fd_values);
    free(ev_values);
    return n;
}
