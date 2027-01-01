#ifndef SCORIA_MOBILE_H
#define SCORIA_MOBILE_H

#include <stdbool.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ScoriaMobileVault ScoriaMobileVault;

/* Static version string; do NOT free with scoria_mobile_string_free. */
const char *scoria_mobile_version(void);

/* Thread-local error message, or NULL. Free non-NULL values with scoria_mobile_string_free. */
char *scoria_mobile_last_error(void);
void scoria_mobile_string_free(char *ptr);

ScoriaMobileVault *scoria_mobile_open(const char *root_utf8);
void scoria_mobile_free(ScoriaMobileVault *vault);

char *scoria_mobile_info_json(const ScoriaMobileVault *vault);
char *scoria_mobile_list_files_json(const ScoriaMobileVault *vault);
char *scoria_mobile_read_note_json(const ScoriaMobileVault *vault, const char *rel_path_utf8);
char *scoria_mobile_render_markdown_html(const char *markdown_utf8, bool strict_line_breaks);

bool scoria_mobile_write_note(
    ScoriaMobileVault *vault,
    const char *rel_path_utf8,
    const char *content_utf8
);
bool scoria_mobile_create_note(
    ScoriaMobileVault *vault,
    const char *rel_path_utf8,
    const char *content_utf8
);
bool scoria_mobile_create_folder(
    ScoriaMobileVault *vault,
    const char *rel_path_utf8
);

char *scoria_mobile_resolve_link(
    const ScoriaMobileVault *vault,
    const char *linktext_utf8,
    const char *source_path_utf8
);
char *scoria_mobile_search_json(
    const ScoriaMobileVault *vault,
    const char *query_utf8,
    size_t max_results
);
char *scoria_mobile_quick_switch_json(
    const ScoriaMobileVault *vault,
    const char *query_utf8,
    size_t max_results
);
char *scoria_mobile_commands_json(
    const ScoriaMobileVault *vault,
    const char *query_utf8,
    size_t max_results
);

char *scoria_mobile_editor_open_json(ScoriaMobileVault *vault, const char *rel_path_utf8);
char *scoria_mobile_editor_sync_json(
    ScoriaMobileVault *vault,
    const char *text_utf8,
    size_t sel_start_utf16,
    size_t sel_end_utf16
);
char *scoria_mobile_editor_action_json(
    ScoriaMobileVault *vault,
    const char *action_utf8,
    size_t sel_start_utf16,
    size_t sel_end_utf16
);
char *scoria_mobile_editor_save_json(ScoriaMobileVault *vault);
void scoria_mobile_editor_close(ScoriaMobileVault *vault);

char *scoria_mobile_settings_json(const ScoriaMobileVault *vault);
char *scoria_mobile_update_settings_json(
    ScoriaMobileVault *vault,
    const char *patch_json_utf8
);
char *scoria_mobile_theme_css(const ScoriaMobileVault *vault);

char *scoria_mobile_bookmarks_json(const ScoriaMobileVault *vault);
char *scoria_mobile_toggle_file_bookmark_json(
    ScoriaMobileVault *vault,
    const char *rel_path_utf8
);
char *scoria_mobile_properties_json(const ScoriaMobileVault *vault);
char *scoria_mobile_tags_json(const ScoriaMobileVault *vault);

char *scoria_mobile_rename_file(
    ScoriaMobileVault *vault,
    const char *from_rel_utf8,
    const char *to_rel_utf8
);
char *scoria_mobile_duplicate_file(
    ScoriaMobileVault *vault,
    const char *rel_path_utf8
);
bool scoria_mobile_trash_file(
    ScoriaMobileVault *vault,
    const char *rel_path_utf8
);
bool scoria_mobile_merge_notes(
    ScoriaMobileVault *vault,
    const char *source_rel_utf8,
    const char *target_rel_utf8
);

#ifdef __cplusplus
}
#endif

#endif /* SCORIA_MOBILE_H */
