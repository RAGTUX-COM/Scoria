#include <jni.h>
#include <stdint.h>
#include <stdlib.h>

#include "scoria_mobile.h"

static jstring take_owned_string(JNIEnv *env, char *owned) {
    if (owned == NULL) {
        return NULL;
    }
    jstring result = (*env)->NewStringUTF(env, owned);
    scoria_mobile_string_free(owned);
    return result;
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeVersion(JNIEnv *env, jclass clazz) {
    (void)clazz;
    const char *ver = scoria_mobile_version();
    return ver != NULL ? (*env)->NewStringUTF(env, ver) : NULL;
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeLastError(JNIEnv *env, jclass clazz) {
    (void)clazz;
    return take_owned_string(env, scoria_mobile_last_error());
}

JNIEXPORT jlong JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeOpen(JNIEnv *env, jclass clazz, jstring root_path) {
    (void)clazz;
    if (root_path == NULL) {
        return 0;
    }
    const char *c_path = (*env)->GetStringUTFChars(env, root_path, NULL);
    if (c_path == NULL) {
        return 0;
    }
    ScoriaMobileVault *vault = scoria_mobile_open(c_path);
    (*env)->ReleaseStringUTFChars(env, root_path, c_path);
    return (jlong)(intptr_t)vault;
}

JNIEXPORT void JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeFree(JNIEnv *env, jclass clazz, jlong handle) {
    (void)env;
    (void)clazz;
    if (handle != 0) {
        scoria_mobile_free((ScoriaMobileVault *)(intptr_t)handle);
    }
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeInfoJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_info_json((const ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeListFilesJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_list_files_json((const ScoriaMobileVault *)(intptr_t)handle)
    );
}
