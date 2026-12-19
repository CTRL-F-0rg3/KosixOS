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

package sun.nio.ch;

import java.io.IOException;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Poller for virtual threads based on poll(2).
 *
 * Registrations are one-shot: a descriptor is removed from the set as soon
 * as it is reported. Changes to the set wake the poller thread through a
 * pipe, so the next poll(2) call sees them.
 */
class KosixPoller extends Poller {
    private static final int WAKEUP_SLICE = 100;

    private final int event;
    private final int wakeupIn;
    private final int wakeupOut;
    private final Map<Integer, Boolean> registered = new ConcurrentHashMap<>();
    private int[] fds = new int[16];
    private int[] events = new int[16];
    private int[] revents = new int[16];

    KosixPoller(boolean read) throws IOException {
        this.event = read ? Net.POLLIN : Net.POLLOUT;
        long fds = IOUtil.makePipe(false);
        this.wakeupIn = (int) (fds >>> 32);
        this.wakeupOut = (int) fds;
    }

    @Override
    void close() throws IOException {
        FileDispatcherImpl.closeIntFD(wakeupIn);
        FileDispatcherImpl.closeIntFD(wakeupOut);
    }

    @Override
    void implStartPoll(int fd) throws IOException {
        registered.put(fd, Boolean.TRUE);
        IOUtil.write1(wakeupOut, (byte) 0);
    }

    @Override
    void implStopPoll(int fd, boolean polled) {
        registered.remove(fd);
    }

    @Override
    void wakeupPoller() throws IOException {
        IOUtil.write1(wakeupOut, (byte) 0);
    }

    @Override
    int poll(int timeout) throws IOException {
        int count = 1;
        ensureCapacity(registered.size() + 1);
        fds[0] = wakeupIn;
        events[0] = Net.POLLIN;
        for (Integer fd : registered.keySet()) {
            if (count == fds.length) break;
            fds[count] = fd;
            events[count] = event;
            count++;
        }
        int slice = (timeout < 0) ? WAKEUP_SLICE : Math.min(timeout, WAKEUP_SLICE);
        int n = KosixPoll.poll(fds, events, revents, count, slice);
        if (n <= 0) {
            return 0;
        }
        int polled = 0;
        if (revents[0] != 0) {
            IOUtil.drain(wakeupIn);
        }
        for (int i = 1; i < count; i++) {
            if (revents[i] != 0 && registered.remove(fds[i]) != null) {
                polled(fds[i]);
                polled++;
            }
        }
        return polled;
    }

    private void ensureCapacity(int size) {
        if (size > fds.length) {
            int capacity = Math.max(size, fds.length * 2);
            fds = new int[capacity];
            events = new int[capacity];
            revents = new int[capacity];
        }
    }
}
