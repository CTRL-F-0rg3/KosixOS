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

package sun.nio.fs;

import java.io.IOException;
import java.nio.file.FileStore;
import java.nio.file.WatchService;
import java.util.Arrays;
import java.util.Collections;
import java.util.Set;

/**
 * The KosixOS file system. KosixOS has no file change notification, so the
 * watch service polls; the only mount point is the root file system.
 */
class KosixFileSystem extends UnixFileSystem {

    private static final Set<String> ATTRIBUTE_VIEWS =
        Set.copyOf(UnixFileSystem.standardFileAttributeViews());

    KosixFileSystem(UnixFileSystemProvider provider, String dir) {
        super(provider, dir);
    }

    @Override
    public Set<String> supportedFileAttributeViews() {
        return ATTRIBUTE_VIEWS;
    }

    @Override
    public WatchService newWatchService() throws IOException {
        return new PollingWatchService();
    }

    @Override
    void copyNonPosixAttributes(int ofd, int nfd) {
    }

    @Override
    Iterable<UnixMountEntry> getMountEntries() {
        try {
            UnixMountEntry[] entries = KosixNativeDispatcher.getmntent();
            return entries == null ? Collections.emptyList() : Arrays.asList(entries);
        } catch (UnixException x) {
            return Collections.emptyList();
        }
    }

    @Override
    FileStore getFileStore(UnixMountEntry entry) throws IOException {
        return new KosixFileStore(this, entry);
    }
}
