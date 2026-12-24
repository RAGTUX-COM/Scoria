//! Splunk SPL.
//!
//! Ported from Prism 1.29.0's `prism-splunk-spl.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static SPLUNK_SPL: Grammar = Grammar::new(&[
    e("comment", &[p(&[r#"`comment\("(?:\\.|[^\\"])*"\)`"#])]),
    e("string", &[pf(&[r#""(?:\\.|[^\\"])*""#], GR)]),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:abstract|accum|addcoltotals|addinfo|addtotals|analyzefields|anomalies|",
            r"anomalousvalue|anomalydetection|append|appendcols|appendcsv|appendlookup|appendpipe|arules|",
            r"associate|audit|autoregress|bin|bucket|bucketdir|chart|cluster|cofilter|collect|",
            r"concurrency|contingency|convert|correlate|datamodel|dbinspect|dedup|delete|delta|diff|erex|",
            r"eval|eventcount|eventstats|extract|fieldformat|fields|fieldsummary|filldown|fillnull|",
            r"findtypes|folderize|foreach|format|from|gauge|gentimes|geom|geomfilter|geostats|head|",
            r"highlight|history|iconify|input|inputcsv|inputlookup|iplocation|join|kmeans|kv|kvform|",
            r"loadjob|localize|localop|lookup|makecontinuous|makemv|makeresults|map|mcollect|metadata|",
            r"metasearch|meventcollect|mstats|multikv|multisearch|mvcombine|mvexpand|nomv|outlier|",
            r"outputcsv|outputlookup|outputtext|overlap|pivot|predict|rangemap|rare|regex|relevancy|",
            r"reltime|rename|replace|rest|return|reverse|rex|rtorder|run|savedsearch|script|scrub|search|",
            r"searchtxn|selfjoin|sendemail|set|setfields|sichart|sirare|sistats|sitimechart|sitop|sort|",
            r"spath|stats|strcat|streamstats|table|tags|tail|timechart|timewrap|top|transaction|",
            r"transpose|trendline|tscollect|tstats|typeahead|typelearner|typer|union|uniq|untable|where|",
            r"x11|xmlkv|xmlunescape|xpath|xyseries)\b",
        ])],
    ),
    e(
        "operator-word",
        &[pa(&[r"(?i)\b(?:and|as|by|not|or|xor)\b"], 0, &["operator"])],
    ),
    e("function", &[p(&[r"\b\w+(?=\s*\()"])]),
    e("property", &[p(&[r"\b\w+(?=\s*=(?!=))"])]),
    e(
        "date",
        &[pa(
            &[r"\b\d{1,2}/\d{1,2}/\d{1,4}(?:(?::\d{1,2}){3})?\b"],
            0,
            &["number"],
        )],
    ),
    e("number", &[p(&[r"\b\d+(?:\.\d+)?\b"])]),
    e("boolean", &[p(&[r"(?i)\b(?:f|false|t|true)\b"])]),
    e("operator", &[p(&[r"[<>=]=?|[-+*/%|]"])]),
    e("punctuation", &[p(&[r"[()\[\],]"])]),
]);
