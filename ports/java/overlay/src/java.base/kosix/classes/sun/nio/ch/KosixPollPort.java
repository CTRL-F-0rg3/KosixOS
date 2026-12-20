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
import java.nio.channels.spi.AsynchronousChannelProvider;
import java.util.Map;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * AsynchronousChannelGroup implementation based on poll(2).
 *
 * Registered descriptors live in a map (fd -> events). One handler thread
 * at a time polls them together with two pipes: {@code wakeup} for tasks and
 * shutdown, {@code control} to restart poll(2) after the map changed.
 * Registrations are one-shot, a reported descriptor is removed from the map.
 */
final class KosixPollPort extends Port {
    private static final int MAX_EVENTS_TO_POLL = 512;

    private final int wakeupIn;
    private final int wakeupOut;
    private final int controlIn;
    private final int controlOut;
    private final AtomicInteger wakeupCount = new AtomicInteger();
    private final Map<Integer, Integer> registered = new ConcurrentHashMap<>();
    private boolean closed;

    private int[] fds = new int[16];
    private int[] events = new int[16];
    private int[] revents = new int[16];

    static class Event {
        final PollableChannel channel;
        final int events;

        Event(PollableChannel channel, int events) {
            this.channel = channel;
            this.events = events;
        }
    }

    private final ArrayBlockingQueue<Event> queue = new ArrayBlockingQueue<>(MAX_EVENTS_TO_POLL);
    private final Event NEED_TO_POLL = new Event(null, 0);
    private final Event EXECUTE_TASK_OR_SHUTDOWN = new Event(null, 0);

    KosixPollPort(AsynchronousChannelProvider provider, ThreadPool pool) throws IOException {
        super(provider, pool);
        long wakeup = IOUtil.makePipe(false);
        this.wakeupIn = (int) (wakeup >>> 32);
        this.wakeupOut = (int) wakeup;
        long control = IOUtil.makePipe(false);
        this.controlIn = (int) (control >>> 32);
        this.controlOut = (int) control;
        queue.offer(NEED_TO_POLL);
    }

    KosixPollPort start() {
        startThreads(new EventHandlerTask());
        return this;
    }

    private void implClose() {
        synchronized (this) {
            if (closed)
                return;
            closed = true;
        }
        try {
            FileDispatcherImpl.closeIntFD(wakeupIn);
            FileDispatcherImpl.closeIntFD(wakeupOut);
            FileDispatcherImpl.closeIntFD(controlIn);
            FileDispatcherImpl.closeIntFD(controlOut);
        } catch (IOException ignore) { }
    }

    private void wakeup() {
        if (wakeupCount.incrementAndGet() == 1) {
            try {
                IOUtil.write1(wakeupOut, (byte) 0);
            } catch (IOException x) {
                throw new AssertionError(x);
            }
        }
    }

    private void restartPoll() {
        try {
            IOUtil.write1(controlOut, (byte) 0);
        } catch (IOException x) {
            throw new AssertionError(x);
        }
    }

    @Override
    void executeOnHandlerTask(Runnable task) {
        synchronized (this) {
            if (closed)
                throw new RejectedExecutionException();
            offerTask(task);
            wakeup();
        }
    }

    @Override
    void shutdownHandlerTasks() {
        int nThreads = threadCount();
        if (nThreads == 0) {
            implClose();
        } else {
            while (nThreads-- > 0) {
                wakeup();
            }
        }
    }

    @Override
    void startPoll(int fd, int events) {
        registered.put(fd, events);
        restartPoll();
    }

    @Override
    protected void preUnregister(int fd) {
        if (registered.remove(fd) != null) {
            restartPoll();
        }
    }

    private class EventHandlerTask implements Runnable {

        private int fill() {
            int needed = registered.size() + 2;
            if (needed > fds.length) {
                int capacity = Math.max(needed, fds.length * 2);
                fds = new int[capacity];
                events = new int[capacity];
                revents = new int[capacity];
            }
            fds[0] = wakeupIn;
            events[0] = Net.POLLIN;
            fds[1] = controlIn;
            events[1] = Net.POLLIN;
            int count = 2;
            for (Map.Entry<Integer, Integer> e : registered.entrySet()) {
                if (count == fds.length) break;
                fds[count] = e.getKey();
                events[count] = e.getValue();
                count++;
            }
            return count;
        }

        private Event poll() throws IOException {
            try {
                for (;;) {
                    int count = fill();
                    int n = KosixPoll.poll(fds, events, revents, count, -1);
                    if (n <= 0) {
                        continue;
                    }
                    if (revents[1] != 0) {
                        IOUtil.drain(controlIn);
                    }
                    boolean wakeup = revents[0] != 0;
                    if (wakeup && wakeupCount.decrementAndGet() == 0) {
                        IOUtil.drain(wakeupIn);
                    }

                    Event last = null;
                    fdToChannelLock.readLock().lock();
                    try {
                        for (int i = 2; i < count; i++) {
                            if (revents[i] == 0 || registered.remove(fds[i]) == null) {
                                continue;
                            }
                            PollableChannel channel = fdToChannel.get(fds[i]);
                            if (channel == null) {
                                continue;
                            }
                            Event ev = new Event(channel, revents[i]);
                            if (last != null) {
                                queue.offer(last);
                            }
                            last = ev;
                        }
                    } finally {
                        fdToChannelLock.readLock().unlock();
                    }

                    if (wakeup) {
                        if (last != null) {
                            queue.offer(last);
                        }
                        return EXECUTE_TASK_OR_SHUTDOWN;
                    }
                    if (last != null) {
                        return last;
                    }
                }
            } finally {
                queue.offer(NEED_TO_POLL);
            }
        }

        public void run() {
            Invoker.GroupAndInvokeCount myGroupAndInvokeCount = Invoker.getGroupAndInvokeCount();
            final boolean isPooledThread = (myGroupAndInvokeCount != null);
            boolean replaceMe = false;
            Event ev;
            try {
                for (;;) {
                    if (isPooledThread)
                        myGroupAndInvokeCount.resetInvokeCount();
                    try {
                        replaceMe = false;
                        ev = queue.take();
                        if (ev == NEED_TO_POLL) {
                            try {
                                ev = poll();
                            } catch (IOException x) {
                                x.printStackTrace();
                                return;
                            }
                        }
                    } catch (InterruptedException x) {
                        continue;
                    }

                    if (ev == EXECUTE_TASK_OR_SHUTDOWN) {
                        Runnable task = pollTask();
                        if (task == null) {
                            return;
                        }
                        replaceMe = true;
                        task.run();
                        continue;
                    }

                    try {
                        ev.channel.onEvent(ev.events, isPooledThread);
                    } catch (Error | RuntimeException x) {
                        replaceMe = true;
                        throw x;
                    }
                }
            } finally {
                int remaining = threadExit(this, replaceMe);
                if (remaining == 0 && isShutdown()) {
                    implClose();
                }
            }
        }
    }
}
