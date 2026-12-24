//! BASIC.
//!
//! Ported from Prism 1.29.0's `prism-basic.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pf, pi, Grammar, GR};

pub static BASIC: Grammar = Grammar::new(&[
    e("comment", &[pi(&[r"(?i)(?:!|REM\b).+"], 0, &BASIC_COMMENT)]),
    e(
        "string",
        &[pf(&[r#""(?:""|[!#$%\&'()*,/:;<=>?^\w +\-.])*""#], GR)],
    ),
    e(
        "number",
        &[p(&[r"(?i)(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:E[+-]?\d+)?"])],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:AS|BEEP|BLOAD|BSAVE|CALL(?: ABSOLUTE)?|CASE|CHAIN|CHDIR|CLEAR|CLOSE|CLS|COM|",
            r"COMMON|CONST|DATA|DECLARE|DEF(?: FN| SEG|DBL|INT|LNG|SNG|STR)|DIM|DO|DOUBLE|ELSE|ELSEIF|",
            r"END|ENVIRON|ERASE|ERROR|EXIT|FIELD|FILES|FOR|FUNCTION|GET|GOSUB|GOTO|IF|INPUT|INTEGER|",
            r"IOCTL|KEY|KILL|LINE INPUT|LOCATE|LOCK|LONG|LOOP|LSET|MKDIR|NAME|NEXT|OFF|ON(?: COM| ERROR|",
            r" KEY| TIMER)?|OPEN|OPTION BASE|OUT|POKE|PUT|READ|REDIM|REM|RESTORE|RESUME|RETURN|RMDIR|",
            r"RSET|RUN|SELECT CASE|SHARED|SHELL|SINGLE|SLEEP|STATIC|STEP|STOP|STRING|SUB|SWAP|SYSTEM|",
            r"THEN|TIMER|TO|TROFF|TRON|TYPE|UNLOCK|UNTIL|USING|VIEW PRINT|WAIT|WEND|WHILE|WRITE)(?:\$|",
            r"\b)",
        ])],
    ),
    e(
        "function",
        &[p(&[
            r"(?i)\b(?:ABS|ACCESS|ACOS|ANGLE|AREA|ARITHMETIC|ARRAY|ASIN|ASK|AT|ATN|BASE|BEGIN|BREAK|",
            r"CAUSE|CEIL|CHR|CLIP|COLLATE|COLOR|CON|COS|COSH|COT|CSC|DATE|DATUM|DEBUG|DECIMAL|DEF|DEG|",
            r"DEGREES|DELETE|DET|DEVICE|DISPLAY|DOT|ELAPSED|EPS|ERASABLE|EXLINE|EXP|EXTERNAL|EXTYPE|",
            r"FILETYPE|FIXED|FP|GO|GRAPH|HANDLER|IDN|IMAGE|IN|INT|INTERNAL|IP|IS|KEYED|LBOUND|LCASE|LEFT|",
            r"LEN|LENGTH|LET|LINE|LINES|LOG|LOG10|LOG2|LTRIM|MARGIN|MAT|MAX|MAXNUM|MID|MIN|MISSING|MOD|",
            r"NATIVE|NUL|NUMERIC|OF|OPTION|ORD|ORGANIZATION|OUTIN|OUTPUT|PI|POINT|POINTER|POINTS|POS|",
            r"PRINT|PROGRAM|PROMPT|RAD|RADIANS|RANDOMIZE|RECORD|RECSIZE|RECTYPE|RELATIVE|REMAINDER|",
            r"REPEAT|REST|RETRY|REWRITE|RIGHT|RND|ROUND|RTRIM|SAME|SEC|SELECT|SEQUENTIAL|SET|SETTER|SGN|",
            r"SIN|SINH|SIZE|SKIP|SQR|STANDARD|STATUS|STR|STREAM|STYLE|TAB|TAN|TANH|TEMPLATE|TEXT|THERE|",
            r"TIME|TIMEOUT|TRACE|TRANSFORM|TRUNCATE|UBOUND|UCASE|USE|VAL|VARIABLE|VIEWPORT|WHEN|WINDOW|",
            r"WITH|ZER|ZONEWIDTH)(?:\$|\b)",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"(?i)<[=>]?|>=?|[+\-*/^=\&]|\b(?:AND|EQV|IMP|NOT|OR|XOR)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[,;:()]"])]),
]);

pub(super) static BASIC_COMMENT: Grammar = Grammar::new(&[e("keyword", &[p(&[r"(?i)^REM"])])]);
