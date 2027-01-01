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

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeReadNoteJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL) {
        return NULL;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return NULL;
    }
    char *json = scoria_mobile_read_note_json((const ScoriaMobileVault *)(intptr_t)handle, c_rel);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeResolveLink(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring linktext,
    jstring source_path
) {
    (void)clazz;
    if (handle == 0 || linktext == NULL || source_path == NULL) {
        return NULL;
    }
    const char *c_link = (*env)->GetStringUTFChars(env, linktext, NULL);
    if (c_link == NULL) {
        return NULL;
    }
    const char *c_source = (*env)->GetStringUTFChars(env, source_path, NULL);
    if (c_source == NULL) {
        (*env)->ReleaseStringUTFChars(env, linktext, c_link);
        return NULL;
    }
    char *resolved = scoria_mobile_resolve_link(
        (const ScoriaMobileVault *)(intptr_t)handle,
        c_link,
        c_source
    );
    (*env)->ReleaseStringUTFChars(env, source_path, c_source);
    (*env)->ReleaseStringUTFChars(env, linktext, c_link);
    return take_owned_string(env, resolved);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeEditorOpenJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL) {
        return NULL;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return NULL;
    }
    char *json = scoria_mobile_editor_open_json((ScoriaMobileVault *)(intptr_t)handle, c_rel);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeEditorSyncJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring text,
    jint sel_start_utf16,
    jint sel_end_utf16
) {
    (void)clazz;
    if (handle == 0 || text == NULL) {
        return NULL;
    }
    const char *c_text = (*env)->GetStringUTFChars(env, text, NULL);
    if (c_text == NULL) {
        return NULL;
    }
    size_t start = sel_start_utf16 > 0 ? (size_t)sel_start_utf16 : 0;
    size_t end = sel_end_utf16 > 0 ? (size_t)sel_end_utf16 : 0;
    char *json = scoria_mobile_editor_sync_json(
        (ScoriaMobileVault *)(intptr_t)handle,
        c_text,
        start,
        end
    );
    (*env)->ReleaseStringUTFChars(env, text, c_text);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeEditorActionJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring action,
    jint sel_start_utf16,
    jint sel_end_utf16
) {
    (void)clazz;
    if (handle == 0 || action == NULL) {
        return NULL;
    }
    const char *c_action = (*env)->GetStringUTFChars(env, action, NULL);
    if (c_action == NULL) {
        return NULL;
    }
    size_t start = sel_start_utf16 > 0 ? (size_t)sel_start_utf16 : 0;
    size_t end = sel_end_utf16 > 0 ? (size_t)sel_end_utf16 : 0;
    char *json = scoria_mobile_editor_action_json(
        (ScoriaMobileVault *)(intptr_t)handle,
        c_action,
        start,
        end
    );
    (*env)->ReleaseStringUTFChars(env, action, c_action);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeEditorSaveJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_editor_save_json((ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT void JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeEditorClose(JNIEnv *env, jclass clazz, jlong handle) {
    (void)env;
    (void)clazz;
    if (handle != 0) {
        scoria_mobile_editor_close((ScoriaMobileVault *)(intptr_t)handle);
    }
}

static jstring run_query_json(
    JNIEnv *env,
    jlong handle,
    jstring query,
    jint max_results,
    char *(*fn)(const ScoriaMobileVault *, const char *, size_t)
) {
    if (handle == 0 || query == NULL) {
        return NULL;
    }
    const char *c_query = (*env)->GetStringUTFChars(env, query, NULL);
    if (c_query == NULL) {
        return NULL;
    }
    size_t limit = max_results > 0 ? (size_t)max_results : 0;
    char *json = fn((const ScoriaMobileVault *)(intptr_t)handle, c_query, limit);
    (*env)->ReleaseStringUTFChars(env, query, c_query);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeSearchJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring query,
    jint max_results
) {
    (void)clazz;
    return run_query_json(env, handle, query, max_results, scoria_mobile_search_json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeQuickSwitchJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring query,
    jint max_results
) {
    (void)clazz;
    return run_query_json(env, handle, query, max_results, scoria_mobile_quick_switch_json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeCommandsJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring query,
    jint max_results
) {
    (void)clazz;
    return run_query_json(env, handle, query, max_results, scoria_mobile_commands_json);
}

JNIEXPORT jboolean JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeCreateNote(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path,
    jstring content
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL || content == NULL) {
        return JNI_FALSE;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return JNI_FALSE;
    }
    const char *c_content = (*env)->GetStringUTFChars(env, content, NULL);
    if (c_content == NULL) {
        (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
        return JNI_FALSE;
    }
    bool ok = scoria_mobile_create_note((ScoriaMobileVault *)(intptr_t)handle, c_rel, c_content);
    (*env)->ReleaseStringUTFChars(env, content, c_content);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return ok ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeSettingsJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_settings_json((const ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeUpdateSettingsJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring patch_json
) {
    (void)clazz;
    if (handle == 0 || patch_json == NULL) {
        return NULL;
    }
    const char *c_patch = (*env)->GetStringUTFChars(env, patch_json, NULL);
    if (c_patch == NULL) {
        return NULL;
    }
    char *json = scoria_mobile_update_settings_json((ScoriaMobileVault *)(intptr_t)handle, c_patch);
    (*env)->ReleaseStringUTFChars(env, patch_json, c_patch);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeThemeCss(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_theme_css((const ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeBookmarksJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_bookmarks_json((const ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeToggleFileBookmarkJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL) {
        return NULL;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return NULL;
    }
    char *json = scoria_mobile_toggle_file_bookmark_json((ScoriaMobileVault *)(intptr_t)handle, c_rel);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return take_owned_string(env, json);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativePropertiesJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_properties_json((const ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT jboolean JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeCreateFolder(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL) {
        return JNI_FALSE;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return JNI_FALSE;
    }
    bool ok = scoria_mobile_create_folder((ScoriaMobileVault *)(intptr_t)handle, c_rel);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return ok ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeTagsJson(JNIEnv *env, jclass clazz, jlong handle) {
    (void)clazz;
    if (handle == 0) {
        return NULL;
    }
    return take_owned_string(
        env,
        scoria_mobile_tags_json((const ScoriaMobileVault *)(intptr_t)handle)
    );
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeRenameFile(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring from_rel,
    jstring to_rel
) {
    (void)clazz;
    if (handle == 0 || from_rel == NULL || to_rel == NULL) {
        return NULL;
    }
    const char *c_from = (*env)->GetStringUTFChars(env, from_rel, NULL);
    if (c_from == NULL) {
        return NULL;
    }
    const char *c_to = (*env)->GetStringUTFChars(env, to_rel, NULL);
    if (c_to == NULL) {
        (*env)->ReleaseStringUTFChars(env, from_rel, c_from);
        return NULL;
    }
    char *out = scoria_mobile_rename_file((ScoriaMobileVault *)(intptr_t)handle, c_from, c_to);
    (*env)->ReleaseStringUTFChars(env, to_rel, c_to);
    (*env)->ReleaseStringUTFChars(env, from_rel, c_from);
    return take_owned_string(env, out);
}

JNIEXPORT jstring JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeDuplicateFile(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL) {
        return NULL;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return NULL;
    }
    char *out = scoria_mobile_duplicate_file((ScoriaMobileVault *)(intptr_t)handle, c_rel);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return take_owned_string(env, out);
}

JNIEXPORT jboolean JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeTrashFile(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring rel_path
) {
    (void)clazz;
    if (handle == 0 || rel_path == NULL) {
        return JNI_FALSE;
    }
    const char *c_rel = (*env)->GetStringUTFChars(env, rel_path, NULL);
    if (c_rel == NULL) {
        return JNI_FALSE;
    }
    bool ok = scoria_mobile_trash_file((ScoriaMobileVault *)(intptr_t)handle, c_rel);
    (*env)->ReleaseStringUTFChars(env, rel_path, c_rel);
    return ok ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jboolean JNICALL
Java_cc_scoria_mobile_ScoriaNative_nativeMergeNotes(
    JNIEnv *env,
    jclass clazz,
    jlong handle,
    jstring source_rel,
    jstring target_rel
) {
    (void)clazz;
    if (handle == 0 || source_rel == NULL || target_rel == NULL) {
        return JNI_FALSE;
    }
    const char *c_source = (*env)->GetStringUTFChars(env, source_rel, NULL);
    if (c_source == NULL) {
        return JNI_FALSE;
    }
    const char *c_target = (*env)->GetStringUTFChars(env, target_rel, NULL);
    if (c_target == NULL) {
        (*env)->ReleaseStringUTFChars(env, source_rel, c_source);
        return JNI_FALSE;
    }
    bool ok = scoria_mobile_merge_notes((ScoriaMobileVault *)(intptr_t)handle, c_source, c_target);
    (*env)->ReleaseStringUTFChars(env, target_rel, c_target);
    (*env)->ReleaseStringUTFChars(env, source_rel, c_source);
    return ok ? JNI_TRUE : JNI_FALSE;
}
