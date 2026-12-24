//! IchigoJam.
//!
//! Ported from Prism 1.29.0's `prism-ichigojam.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, Grammar, GR};

pub static ICHIGOJAM: Grammar = Grammar::new(&[
    e("comment", &[p(&[r"(?i)(?:\B'|REM)(?:[^\n\r]*)"])]),
    e(
        "string",
        &[pf(&[r#""(?:""|[!#$%\&'()*,/:;<=>?^\w +\-.])*""#], GR)],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)\B#[0-9A-F]+|\B`[01]+|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:E[+-]?\d+)?",
        ])],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:BEEP|BPS|CASE|CLEAR|CLK|CLO|CLP|CLS|CLT|CLV|CONT|COPY|ELSE|END|FILE|FILES|FOR|",
            r"GOSUB|GOTO|GSB|IF|INPUT|KBD|LED|LET|LIST|LOAD|LOCATE|LRUN|NEW|NEXT|OUT|PLAY|POKE|PRINT|PWM|",
            r"REM|RENUM|RESET|RETURN|RIGHT|RTN|RUN|SAVE|SCROLL|SLEEP|SRND|STEP|STOP|SUB|TEMPO|THEN|TO|",
            r"UART|VIDEO|WAIT)(?:\$|\b)",
        ])],
    ),
    e(
        "function",
        &[p(&[
            r"(?i)\b(?:ABS|ANA|ASC|BIN|BTN|DEC|END|FREE|HELP|HEX|I2CR|I2CW|IN|INKEY|LEN|LINE|PEEK|RND|",
            r"SCR|SOUND|STR|TICK|USR|VER|VPEEK|ZER)(?:\$|\b)",
        ])],
    ),
    e("label", &[p(&[r"(?:\B@\S+)"])]),
    e(
        "operator",
        &[p(&[
            r"(?i)<[=>]?|>=?|\|\||&&|[+\-*/=|\&^\~!]|\b(?:AND|NOT|OR)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[\[,;:()\]]"])]),
]);
