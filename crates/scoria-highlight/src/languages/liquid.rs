//! Liquid.
//!
//! Ported from Prism 1.29.0's `prism-markup.js`, `prism-markup-templating.js`, `prism-liquid.js`,
//! `prism-css.js`, `prism-javascript.js` and `prism-actionscript.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static LIQUID: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(
            &[r"(^\{%\s*comment\s*%\})[\s\S]+(?=\{%\s*endcomment\s*%\}$)"],
            LB,
        )],
    ),
    e(
        "delimiter",
        &[pa(
            &[r"^\{(?:\{\{|[%\{])-?|-?(?:\}\}|[%\}])\}$"],
            0,
            &["punctuation"],
        )],
    ),
    e("string", &[pf(&[r#""[^"]*"|'[^']*'"#], GR)]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:as|assign|break|(?:end)?(?:capture|case|comment|for|form|if|paginate|raw|style|",
            r"tablerow|unless)|continue|cycle|decrement|echo|else|elsif|in|include|increment|limit|",
            r"liquid|offset|range|render|reversed|section|when|with)\b",
        ])],
    ),
    e(
        "object",
        &[p(&[
            r"\b(?:address|all_country_option_tags|article|block|blog|cart|checkout|collection|color|",
            r"country|country_option_tags|currency|current_page|current_tags|customer|customer_address|",
            r"date|discount_allocation|discount_application|external_video|filter|filter_value|font|",
            r"forloop|fulfillment|generic_file|gift_card|group|handle|image|line_item|link|linklist|",
            r"localization|location|measurement|media|metafield|model|model_source|order|page|",
            r"page_description|page_image|page_title|part|policy|product|product_option|recommendations|",
            r"request|robots|routes|rule|script|search|selling_plan|selling_plan_allocation|",
            r"selling_plan_group|shipping_method|shop|shop_locale|sitemap|store_availability|tax_line|",
            r"template|theme|transaction|unit_price_measurement|user_agent|variant|video|video_source)\b",
        ])],
    ),
    e(
        "function",
        &[
            pa(&[r"(\|\s*)\w+"], LB, &["filter"]),
            pf(&[r"(\.\s*)(?:first|last|size)"], LB),
        ],
    ),
    e("boolean", &[p(&[r"\b(?:false|nil|true)\b"])]),
    e("range", &[pa(&[r"\.\."], 0, &["operator"])]),
    e("number", &[p(&[r"\b\d+(?:\.\d+)?\b"])]),
    e(
        "operator",
        &[p(&[
            r"[!=]=|<>|[<>]=?|[|?:=-]|\b(?:and|contains(?=\s)|or)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[.,\[\]()]"])]),
    e("empty", &[pa(&[r"\bempty\b"], 0, &["keyword"])]),
]);
