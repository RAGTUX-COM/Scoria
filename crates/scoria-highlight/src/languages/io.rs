//! Io.
//!
//! Ported from Prism 1.29.0's `prism-io.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pf, Grammar, GR, LB};

pub static IO: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(
            &[r"(^|[^\\])(?:/\*[\s\S]*?(?:\*/|$)|//.*|#.*)"],
            LB | GR,
        )],
    ),
    e(
        "triple-quoted-string",
        &[pa(
            &[r#""""(?:\\[\s\S]|(?!""")[^\\])*""""#],
            GR,
            &["string"],
        )],
    ),
    e("string", &[pf(&[r#""(?:\\.|[^\\\r\n"])*""#], GR)]),
    e(
        "keyword",
        &[p(&[
            r"\b(?:activate|activeCoroCount|asString|block|break|call|catch|clone|collectGarbage|",
            r"compileString|continue|do|doFile|doMessage|doString|else|elseif|exit|for|foreach|forward|",
            r"getEnvironmentVariable|getSlot|hasSlot|if|ifFalse|ifNil|ifNilEval|ifTrue|isActive|isNil|",
            r"isResumable|list|message|method|parent|pass|pause|perform|performWithArgList|print|println|",
            r"proto|raise|raiseResumable|removeSlot|resend|resume|schedulerSleepSeconds|self|sender|",
            r"setSchedulerSleepSeconds|setSlot|shallowCopy|slotNames|super|system|then|thisBlock|",
            r"thisContext|try|type|uniqueId|updateSlot|wait|while|write|yield)\b",
        ])],
    ),
    e(
        "builtin",
        &[p(&[
            r"\b(?:Array|AudioDevice|AudioMixer|BigNum|Block|Box|Buffer|CFunction|CGI|Color|Curses|DBM|",
            r"DNSResolver|DOConnection|DOProxy|DOServer|Date|Directory|Duration|DynLib|Error|Exception|",
            r"FFT|File|Fnmatch|Font|Future|GL|GLE|GLScissor|GLU|GLUCylinder|GLUQuadric|GLUSphere|GLUT|",
            r"Host|Image|Importer|LinkList|List|Lobby|Locals|MD5|MP3Decoder|MP3Encoder|Map|Message|Movie|",
            r"Notification|Number|Object|OpenGL|Point|Protos|Random|Regex|SGML|SGMLElement|SGMLParser|",
            r"SQLite|Sequence|Server|ShowMessage|SleepyCat|SleepyCatCursor|Socket|SocketManager|Sound|",
            r"Soup|Store|String|Tree|UDPSender|UPDReceiver|URL|User|Warning|WeakLink)\b",
        ])],
    ),
    e("boolean", &[p(&[r"\b(?:false|nil|true)\b"])]),
    e(
        "number",
        &[p(&[
            r"(?i)\b0x[\da-f]+\b|(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:e-?\d+)?",
        ])],
    ),
    e(
        "operator",
        &[p(&[
            r"[=!*/%+\-^\&|]=|>>?=?|<<?=?|:?:?=|\+\+?|--?|\*\*?|//?|%|\|\|?|&&?|\b(?:and|not|or|",
            r"return)\b|@@?|\?\??|\.\.",
        ])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
]);
