//! Visual Basic (`vb`, `vba`).
//!
//! Ported from Prism 1.29.0's `prism-visual-basic.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, pi, Grammar, GR};

pub static VISUAL_BASIC: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pi(
            &[r"(?i)(?:['‘’]|REM\b)(?:[^\r\n_]|_(?:\r\n?|\n)?)*"],
            0,
            &VISUAL_BASIC_COMMENT,
        )],
    ),
    e(
        "directive",
        &[pa(
            &[
                r"(?i)#(?:Const|Else|ElseIf|End|ExternalChecksum|ExternalSource|If|",
                r"Region)(?:\b_[ \t]*(?:\r\n?|\n)|.)+",
            ],
            GR,
            &["property"],
        )],
    ),
    e(
        "string",
        &[pf(&[r#"(?i)\$?["“”](?:["“”]{2}|[^"“”])*["“”]C?"#], GR)],
    ),
    e(
        "date",
        &[pa(
            &[
                r"(?i)#[ \t]*(?:\d+([/-])\d+\1\d+(?:[ \t]+(?:\d+[ \t]*(?:AM|PM)|",
                r"\d+:\d+(?::\d+)?(?:[ \t]*(?:AM|PM))?))?|\d+[ \t]*(?:AM|PM)|\d+:\d+(?::\d+)?(?:[ \t]*(?:AM|",
                r"PM))?)[ \t]*#",
            ],
            0,
            &["number"],
        )],
    ),
    e(
        "number",
        &[p(&[
            r"(?i)(?:(?:\b\d+(?:\.\d+)?|\.\d+)(?:E[+-]?\d+)?|&[HO][\dA-F]+)(?:[FRD]|U?[ILS])?",
        ])],
    ),
    e("boolean", &[p(&[r"(?i)\b(?:False|Nothing|True)\b"])]),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:AddHandler|AddressOf|Alias|And(?:Also)?|As|Boolean|ByRef|Byte|ByVal|Call|Case|",
            r"Catch|C(?:Bool|Byte|Char|Date|Dbl|Dec|Int|Lng|Obj|SByte|Short|Sng|Str|Type|UInt|ULng|",
            r"UShort)|Char|Class|Const|Continue|Currency|Date|Decimal|Declare|Default|Delegate|Dim|",
            r"DirectCast|Do|Double|Each|Else(?:If)?|End(?:If)?|Enum|Erase|Error|Event|Exit|Finally|For|",
            r"Friend|Function|Get(?:Type|XMLNamespace)?|Global|GoSub|GoTo|Handles|If|Implements|Imports|",
            r"In|Inherits|Integer|Interface|Is|IsNot|Let|Lib|Like|Long|Loop|Me|Mod|Module|Must(?:Inherit|",
            r"Override)|My(?:Base|Class)|Namespace|Narrowing|New|Next|Not(?:Inheritable|Overridable)?|",
            r"Object|Of|On|Operator|Option(?:al)?|Or(?:Else)?|Out|Overloads|Overridable|Overrides|",
            r"ParamArray|Partial|Private|Property|Protected|Public|RaiseEvent|ReadOnly|ReDim|",
            r"RemoveHandler|Resume|Return|SByte|Select|Set|Shadows|Shared|short|Single|Static|Step|Stop|",
            r"String|Structure|Sub|SyncLock|Then|Throw|To|Try|TryCast|Type|TypeOf|U(?:Integer|Long|",
            r"Short)|Until|Using|Variant|Wend|When|While|Widening|With(?:Events)?|WriteOnly|Xor)\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[r"[+\-*/\\^<=>\&#@$%!]|\b_(?=[ \t]*[\r\n])"])],
    ),
    e("punctuation", &[p(&[r"[{}().,:?]"])]),
]);

pub(super) static VISUAL_BASIC_COMMENT: Grammar =
    Grammar::new(&[e("keyword", &[p(&[r"(?i)^REM"])])]);
