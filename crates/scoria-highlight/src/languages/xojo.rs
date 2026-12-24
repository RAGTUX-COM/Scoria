//! Xojo (REALbasic).
//!
//! Ported from Prism 1.29.0's `prism-xojo.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR};

pub static XOJO: Grammar = Grammar::new(&[
    e("comment", &[pf(&[r"(?i)(?:'|//|Rem\b).+"], GR)]),
    e("string", &[pf(&[r#""(?:""|[^"])*""#], GR)]),
    e(
        "number",
        &[
            p(&[r"(?i)(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:E[+-]?\d+)?"]),
            p(&[r"(?i)&[bchou][a-z\d]+"]),
        ],
    ),
    e(
        "directive",
        &[pa(
            &[r"(?i)#(?:Else|ElseIf|Endif|If|Pragma)\b"],
            0,
            &["property"],
        )],
    ),
    e(
        "keyword",
        &[p(&[
            r"(?i)\b(?:AddHandler|App|Array|As(?:signs)?|Auto|Boolean|Break|By(?:Ref|Val)|Byte|Call|Case|",
            r"Catch|CFStringRef|CGFloat|Class|Color|Const|Continue|CString|Currency|CurrentMethodName|",
            r"Declare|Delegate|Dim|Do(?:uble|wnTo)?|Each|Else(?:If)?|End|Enumeration|Event|Exception|",
            r"Exit|Extends|False|Finally|For|Function|Get|GetTypeInfo|Global|GOTO|If|Implements|In|",
            r"Inherits|Int(?:8|16|32|64|eger|erface)?|Lib|Loop|Me|Module|Next|Nil|Object|Optional|OSType|",
            r"ParamArray|Private|Property|Protected|PString|Ptr|Raise(?:Event)?|ReDim|RemoveHandler|",
            r"Return|Select(?:or)?|Self|Set|Shared|Short|Single|Soft|Static|Step|String|Sub|Super|Text|",
            r"Then|To|True|Try|Ubound|UInt(?:8|16|32|64|eger)?|Until|Using|Var(?:iant)?|Wend|While|",
            r"WindowPtr|WString)\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"(?i)<[=>]?|>=?|[+\-*/\\^=]|\b(?:AddressOf|And|Ctype|IsA?|Mod|New|Not|Or|WeakAddressOf|",
            r"Xor)\b",
        ])],
    ),
    e("punctuation", &[p(&[r"[.,;:()]"])]),
]);
