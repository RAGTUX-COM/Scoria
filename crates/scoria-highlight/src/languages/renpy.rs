//! Ren'py (`rpy`).
//!
//! Ported from Prism 1.29.0's `prism-renpy.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR, LB};

pub static RENPY: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"(^|[^\\])#.+"], LB)]),
    e(
        "string",
        &[pf(
            &[
                r#"(?m)("""|''')[\s\S]+?\1|("|')(?:\\.|(?!\2)[^\\])*\2|(?:^#?(?:(?:[0-9a-fA-F]){3}|"#,
                r"[0-9a-fA-F]{6})$)",
            ],
            GR,
        )],
    ),
    e("function", &[p(&[r"(?i)\b[a-z_]\w*(?=\()"])]),
    e(
        "property",
        &[p(&[
            r"\b(?:Update|UpdateVersion|action|activate_sound|adv_nvl_transition|after_load_transition|",
            r"align|alpha|alt|anchor|antialias|area|auto|background|bar_invert|bar_resizing|bar_vertical|",
            r"black_color|bold|bottom_bar|bottom_gutter|bottom_margin|bottom_padding|box_reverse|",
            r"box_wrap|can_update|caret|child|color|crop|default_afm_enable|default_afm_time|",
            r"default_fullscreen|default_text_cps|developer|directory_name|drag_handle|drag_joined|",
            r"drag_name|drag_raise|draggable|dragged|drop_shadow|drop_shadow_color|droppable|dropped|",
            r"easein|easeout|edgescroll|end_game_transition|end_splash_transition|",
            r"enter_replay_transition|enter_sound|enter_transition|enter_yesno_transition|",
            r"executable_name|exit_replay_transition|exit_sound|exit_transition|exit_yesno_transition|",
            r"fadein|fadeout|first_indent|first_spacing|fit_first|focus|focus_mask|font|foreground|",
            r"game_main_transition|get_installed_packages|google_play_key|google_play_salt|ground|",
            r"has_music|has_sound|has_voice|height|help|hinting|hover|hover_background|hover_color|",
            r"hover_sound|hovered|hyperlink_functions|idle|idle_color|image_style|include_update|",
            r"insensitive|insensitive_background|insensitive_color|inside|intra_transition|italic|",
            r"justify|kerning|keyboard_focus|language|layer_clipping|layers|layout|left_bar|left_gutter|",
            r"left_margin|left_padding|length|line_leading|line_overlap_split|line_spacing|linear|",
            r"main_game_transition|main_menu_music|maximum|min_width|minimum|minwidth|modal|mouse|",
            r"mousewheel|name|narrator_menu|newline_indent|nvl_adv_transition|offset|order_reverse|",
            r"outlines|overlay_functions|pos|position|prefix|radius|range|rest_indent|right_bar|",
            r"right_gutter|right_margin|right_padding|rotate|rotate_pad|ruby_style|sample_sound|",
            r"save_directory|say_attribute_transition|screen_height|screen_width|scrollbars|",
            r"selected_hover|selected_hover_color|selected_idle|selected_idle_color|selected_insensitive|",
            r"show_side_image|show_two_window|side_spacing|side_xpos|side_ypos|size|size_group|slow_cps|",
            r"slow_cps_multiplier|spacing|strikethrough|subpixel|text_align|text_style|text_xpos|",
            r"text_y_fudge|text_ypos|thumb|thumb_offset|thumb_shadow|thumbnail_height|thumbnail_width|",
            r"time|top_bar|top_gutter|top_margin|top_padding|translations|underline|unscrollable|update|",
            r"value|version|version_name|version_tuple|vertical|width|window_hide_transition|window_icon|",
            r"window_left_padding|window_show_transition|window_title|windows_icon|xadjustment|xalign|",
            r"xanchor|xanchoraround|xaround|xcenter|xfill|xinitial|xmargin|xmaximum|xminimum|xoffset|",
            r"xofsset|xpadding|xpos|xsize|xzoom|yadjustment|yalign|yanchor|yanchoraround|yaround|ycenter|",
            r"yfill|yinitial|ymargin|ymaximum|yminimum|yoffset|ypadding|ypos|ysize|ysizexysize|yzoom|",
            r"zoom|zorder)\b",
        ])],
    ),
    e(
        "tag",
        &[p(&[
            r"\b(?:bar|block|button|buttoscreenn|drag|draggroup|fixed|frame|grid|[hv]box|hotbar|hotspot|",
            r"image|imagebutton|imagemap|input|key|label|menu|mm_menu_frame|mousearea|nvl|parallel|",
            r"screen|self|side|tag|text|textbutton|timer|vbar|viewport|window)\b|\$",
        ])],
    ),
    e(
        "keyword",
        &[p(&[
            r"\b(?:None|add|adjustment|alignaround|allow|angle|animation|around|as|assert|behind|",
            r"box_layout|break|build|cache|call|center|changed|child_size|choice|circles|class|clear|",
            r"clicked|clipping|clockwise|config|contains|continue|corner1|corner2|counterclockwise|def|",
            r"default|define|del|delay|disabled|disabled_text|dissolve|elif|else|event|except|exclude|",
            r"exec|expression|fade|finally|for|from|function|global|gm_root|has|hide|id|if|import|in|",
            r"init|is|jump|knot|lambda|left|less_rounded|mm_root|movie|music|null|on|onlayer|pass|pause|",
            r"persistent|play|print|python|queue|raise|random|renpy|repeat|return|right|rounded_window|",
            r"scene|scope|set|show|slow|slow_abortable|slow_done|sound|stop|store|style|style_group|",
            r"substitute|suffix|theme|transform|transform_anchor|transpose|try|ui|unhovered|updater|use|",
            r"voice|while|widget|widget_hover|widget_selected|widget_text|yield)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:[Ff]alse|[Tt]rue)\b"])]),
    e(
        "number",
        &[p(&[
            r"(?i)(?:\b(?:0[bo])?(?:(?:\d|0x[\da-f])[\da-f]*(?:\.\d*)?)|\B\.\d+)(?:e[+-]?\d+)?j?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"[-+%=]=?|!=|\*\*?=?|//?=?|<[<=>]?|>[=>]?|[\&|^\~]|\b(?:and|at|not|or|with)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);
