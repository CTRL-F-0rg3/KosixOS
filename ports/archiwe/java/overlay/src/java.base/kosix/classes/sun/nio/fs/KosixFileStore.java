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
import java.util.Arrays;

class KosixFileStore extends UnixFileStore {

    KosixFileStore(UnixPath file) throws IOException {
        super(file);
    }

    KosixFileStore(UnixFileSystem fs, UnixMountEntry entry) throws IOException {
        super(fs, entry);
    }

    /**
     * Walks up from the file to the last directory on the same device and
     * returns the mount entry for it.
     */
    @Override
    UnixMountEntry findMountEntry() throws IOException {
        UnixFileSystem fs = file().getFileSystem();
        UnixPath path = null;
        try {
            path = new UnixPath(fs, UnixNativeDispatcher.realpath(file()));
        } catch (UnixException x) {
            x.rethrowAsIOException(file());
        }

        UnixPath parent = path.getParent();
        while (parent != null) {
            UnixFileAttributes attrs = null;
            try {
                attrs = UnixFileAttributes.get(parent, true);
            } catch (UnixException x) {
                x.rethrowAsIOException(parent);
            }
            if (attrs.dev() != dev())
                break;
            path = parent;
            parent = parent.getParent();
        }

        byte[] dir = path.asByteArray();
        UnixMountEntry root = null;
        for (UnixMountEntry entry : fs.getMountEntries()) {
            if (Arrays.equals(dir, entry.dir()))
                return entry;
            if (entry.dir().length == 1 && entry.dir()[0] == '/')
                root = entry;
        }
        if (root != null)
            return root;
        throw new IOException("Mount point not found");
    }
}
