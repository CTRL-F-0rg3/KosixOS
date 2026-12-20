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
#include <string.h>
#include <sys/stat.h>

#include "jni.h"
#include "jni_util.h"

#include "sun_nio_fs_KosixNativeDispatcher.h"

static jfieldID entry_name;
static jfieldID entry_dir;
static jfieldID entry_fstype;
static jfieldID entry_options;
static jfieldID entry_dev;
static jclass entry_cls;

static void throwUnixException(JNIEnv* env, int errnum) {
    jobject x = JNU_NewObjectByName(env, "sun/nio/fs/UnixException", "(I)V", errnum);
    if (x != NULL) {
        (*env)->Throw(env, x);
    }
}

static jbyteArray bytes(JNIEnv* env, const char* s) {
    jsize len = (jsize) strlen(s);
    jbyteArray array = (*env)->NewByteArray(env, len);
    if (array != NULL) {
        (*env)->SetByteArrayRegion(env, array, 0, len, (const jbyte*) s);
    }
    return array;
}

JNIEXPORT void JNICALL
Java_sun_nio_fs_KosixNativeDispatcher_init(JNIEnv* env, jclass this)
{
    jclass clazz = (*env)->FindClass(env, "sun/nio/fs/UnixMountEntry");
    CHECK_NULL(clazz);
    entry_name = (*env)->GetFieldID(env, clazz, "name", "[B");
    CHECK_NULL(entry_name);
    entry_dir = (*env)->GetFieldID(env, clazz, "dir", "[B");
    CHECK_NULL(entry_dir);
    entry_fstype = (*env)->GetFieldID(env, clazz, "fstype", "[B");
    CHECK_NULL(entry_fstype);
    entry_options = (*env)->GetFieldID(env, clazz, "opts", "[B");
    CHECK_NULL(entry_options);
    entry_dev = (*env)->GetFieldID(env, clazz, "dev", "J");
    CHECK_NULL(entry_dev);
    entry_cls = (*env)->NewGlobalRef(env, clazz);
    if (entry_cls == NULL) {
        JNU_ThrowOutOfMemoryError(env, NULL);
    }
}

/*
 * KosixOS has a single root file system and no mount table, so the table
 * is one entry for "/".
 */
JNIEXPORT jobjectArray JNICALL
Java_sun_nio_fs_KosixNativeDispatcher_getmntent(JNIEnv* env, jclass this)
{
    struct stat st;
    if (stat("/", &st) != 0) {
        throwUnixException(env, errno);
        return NULL;
    }

    jobject entry = (*env)->AllocObject(env, entry_cls);
    CHECK_NULL_RETURN(entry, NULL);

    const char* fields[][2] = {
        { "kosix", NULL }, { "/", NULL }, { "kosixfs", NULL }, { "rw", NULL }
    };
    jfieldID ids[] = { entry_name, entry_dir, entry_fstype, entry_options };
    for (int i = 0; i < 4; i++) {
        jbyteArray value = bytes(env, fields[i][0]);
        CHECK_NULL_RETURN(value, NULL);
        (*env)->SetObjectField(env, entry, ids[i], value);
        (*env)->DeleteLocalRef(env, value);
    }
    (*env)->SetLongField(env, entry, entry_dev, (jlong) st.st_dev);

    jobjectArray result = (*env)->NewObjectArray(env, 1, entry_cls, NULL);
    CHECK_NULL_RETURN(result, NULL);
    (*env)->SetObjectArrayElement(env, result, 0, entry);
    return result;
}
