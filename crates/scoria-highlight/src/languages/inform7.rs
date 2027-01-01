//! Inform 7.
//!
//! Ported from Prism 1.29.0's `prism-inform7.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR, LB};

pub static INFORM7: Grammar = Grammar::new(&[
    e("string", &[pi(&[r#""[^"]*""#], 0, &INFORM7_STRING)]),
    e("comment", &[pf(&[r"\[[^\[\]]+\]"], GR)]),
    e(
        "title",
        &[pa(
            &[r"(?im)^[ \t]*(?:book|chapter|part(?! of)|section|table|volume)\b.+"],
            0,
            &["important"],
        )],
    ),
    e(
        "number",
        &[pf(
            &[
                r"(?i)(^|[^-])(?:\b\d+(?:\.\d+)?(?:\^\d+)?(?:(?!\d)\w+)?|\b(?:eight|eleven|five|four|nine|",
                r"one|seven|six|ten|three|twelve|two))\b(?!-)",
            ],
            LB,
        )],
    ),
    e(
        "verb",
        &[pa(
            &[
                r"(?i)(^|[^-])\b(?:answering|applying to|are|asking|attacking|be(?:ing)?|burning|buying|",
                r"called|carries|carry(?! out)|carrying|climbing|closing|conceal(?:ing|s)?|consulting|",
                r"contain(?:ing|s)?|cutting|drinking|dropping|eating|enclos(?:es?|ing)|entering|examining|",
                r"exiting|getting|giving|going|ha(?:s|ve|ving)|hold(?:ing|s)?|impl(?:ies|y)|incorporat(?:es?|",
                r"ing)|inserting|is|jumping|kissing|listening|locking|looking|mean(?:ing|s)?|opening|",
                r"provid(?:es?|ing)|pulling|pushing|putting|relat(?:es?|ing)|removing|searching|see(?:ing|",
                r"s)?|setting|showing|singing|sleeping|smelling|squeezing|support(?:ing|s)?|swearing|",
                r"switching|taking|tasting|telling|thinking|throwing|touching|turning|tying|unlock(?:ing|s)?|",
                r"var(?:ies|y|ying)|waiting|waking|waving|wear(?:ing|s)?)\b(?!-)",
            ],
            LB,
            &["operator"],
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)(^|[^-])\b(?:after|before|carry out|check|continue the action|definition(?= *:)|",
                r"do nothing|else|end (?:if|the story|unless)|every turn|if|include|instead(?: of)?|let|move|",
                r"no|now|otherwise|repeat|report|resume the story|rule for|running through|say(?:ing)?|",
                r"stop the action|test|try(?:ing)?|understand|unless|use|when|while|yes)\b(?!-)",
            ],
            LB,
        )],
    ),
    e(
        "property",
        &[pa(
            &[
                r"(?i)(^|[^-])\b(?:adjacent(?! to)|carried|closed|concealed|contained|dark|described|edible|",
                r"empty|enclosed|enterable|even|female|fixed in place|full|handled|held|improper-named|",
                r"incorporated|inedible|invisible|lighted|lit|lock(?:able|ed)|male|marked for listing|",
                r"mentioned|negative|neuter|non-(?:empty|full|recurring)|odd|opaque|open(?:able)?|",
                r"plural-named|portable|positive|privately-named|proper-named|provided|publically-named|",
                r"pushable between rooms|recurring|related|rubbing|scenery|seen|singular-named|supported|",
                r"swinging|switch(?:able|ed(?: off| on)?)|touch(?:able|ed)|transparent|unconcealed|",
                r"undescribed|unlit|unlocked|unmarked for listing|unmentioned|unopenable|untouchable|",
                r"unvisited|variable|visible|visited|wearable|worn)\b(?!-)",
            ],
            LB,
            &["symbol"],
        )],
    ),
    e(
        "position",
        &[pa(
            &[
                r"(?i)(^|[^-])\b(?:above|adjacent to|back side of|below|between|down|east|everywhere|",
                r"front side|here|in|inside(?: from)?|north(?:east|west)?|nowhere|on(?: top of)?|other side|",
                r"outside(?: from)?|parts? of|regionally in|south(?:east|west)?|through|up|west|",
                r"within)\b(?!-)",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "type",
        &[pa(
            &[
                r"(?i)(^|[^-])\b(?:actions?|activit(?:ies|y)|actors?|animals?|backdrops?|containers?|",
                r"devices?|directions?|doors?|holders?|kinds?|lists?|m[ae]n|nobody|nothing|nouns?|numbers?|",
                r"objects?|people|persons?|player(?:'s holdall)?|regions?|relations?|rooms?|rule(?:book)?s?|",
                r"scenes?|someone|something|supporters?|tables?|texts?|things?|time|vehicles?|",
                r"wom[ae]n)\b(?!-)",
            ],
            LB,
            &["variable"],
        )],
    ),
    e("punctuation", &[p(&[r"[.,:;(){}]"])]),
    e("text", &[pa(&[r"\S(?:\s*\S)*"], 0, &["comment"])]),
]);

pub(super) static INFORM7_STRING: Grammar = Grammar::new(&[e(
    "substitution",
    &[pi(&[r"\[[^\[\]]+\]"], 0, &INFORM7_STRING_SUBSTITUTION)],
)]);

pub(super) static INFORM7_STRING_SUBSTITUTION: Grammar = Grammar::with_rest(
    &[e("delimiter", &[pa(&[r"\[|\]"], 0, &["punctuation"])])],
    &INFORM7,
);
