//! `obsidian://` URIs: the six actions Obsidian documents that Scoria
//! answers, parsed into what the workspace does for each, and any other
//! action kept as written for the community plugin that lists it, if one
//! does.
//!
//! `open`, `new`, `search` and `daily` are implemented from Obsidian's
//! public help ("Obsidian URI"); no URI of those four was driven against a
//! running Obsidian. `unique` and `choose-vault` were, on 1.15.1
//! ([[Specification#The unique and choose-vault URI actions, Obsidian 1.15.1]]).
//! The scheme is `obsidian://<action>?<params>`, every parameter value
//! percent-encoded:
//!
//! - `open` — `vault` (name or id), and either `file` (a note's name, the
//!   way a wikilink names it, `.md` implied) or `path` (vault-relative, the
//!   extension included);
//! - `new` — `vault`, the note as `name` or `file` (`.md` implied) or
//!   `path`, `content`, and the flags `silent` (do not open it), `append`,
//!   `prepend` and `overwrite` for a note that exists;
//! - `search` — `vault` and `query`;
//! - `daily` — `vault`: today's daily note;
//! - `unique` — the Unique note creator's: `vault`, `content` or
//!   `clipboard` (the clipboard's text, which wins over `content`),
//!   `silent` (do not open it) and `paneType` (`tab`, `split`, `window`).
//!   What names a note for `new` (`name`, `file`) and what writes into one
//!   that exists (`append`, `prepend`, `overwrite`) are ignored: the note
//!   is always a new one, named by the plugin. With the plugin off the
//!   action is nobody's;
//! - `choose-vault` — the vault chooser, whatever else the link says: a
//!   `vault` is not looked at, not even to refuse it;
//! - any other action — Obsidian's `registerObsidianProtocolHandler`: the
//!   parameters go, decoded and otherwise as written, to the enabled plugin
//!   whose manifest lists the action, once the person has said the link may
//!   run it ([[Specification#Scoria plugins (experimental)]], *Links*). A
//!   URI comes from outside the app, from a web page or another program.
//!
//! A `vault` naming another vault is refused rather than opened: Scoria
//! shows one vault per window and does not switch under a URI. What the
//! desktop entry registers is `scoria://`, the same grammar under Scoria's
//! own name, because Obsidian owns `obsidian://` on a machine that has it
//! (`tools/linux-desktop/install.sh --obsidian-scheme` claims the other one
//! on a machine that has not). Either way the URI reaches Scoria as a
//! command-line argument, which a second run hands to the window already
//! open, or over the control socket's `uri` method.

use crate::open_link::shown_start;

/// One parsed URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uri {
    Open {
        vault: Option<String>,
        file: Option<String>,
        path: Option<String>,
    },
    New {
        vault: Option<String>,
        /// `name` or `file`: a note's name, `.md` implied.
        name: Option<String>,
        /// `path`: vault-relative, the extension included.
        path: Option<String>,
        content: Option<String>,
        silent: bool,
        append: bool,
        prepend: bool,
        overwrite: bool,
    },
    Search {
        vault: Option<String>,
        query: Option<String>,
    },
    Daily {
        vault: Option<String>,
    },
    /// The Unique note creator's "Create new unique note", from a link.
    Unique {
        vault: Option<String>,
        content: Option<String>,
        /// The note's text is the clipboard's, whatever `content` says.
        clipboard: bool,
        silent: bool,
        pane: Pane,
    },
    /// The vault chooser. It has no `vault`: Obsidian opens the chooser for
    /// a link naming the open vault, another one or one nobody knows alike.
    ChooseVault,
    /// An action that is none of Scoria's own: a plugin's, or nobody's.
    Other {
        /// In lower case, as the four are matched.
        action: String,
        vault: Option<String>,
        /// Every parameter in the order written, decoded: the key as
        /// written (the four's are folded to lower case, a plugin's are its
        /// own), a key without `=` with an empty value, a repeated key
        /// repeated.
        params: Vec<(String, String)>,
    },
}

/// Where a link's note opens: `paneType`. Obsidian 1.15.1 opened the
/// unique note in a new tab for `tab`, beside the tab in hand for `split`
/// and in a window of its own for `window`; any other value, and none, is
/// the tab in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    Current,
    Tab,
    Split,
    Window,
}

impl Pane {
    fn named(value: Option<&str>) -> Pane {
        match value {
            Some("tab") => Pane::Tab,
            Some("split") => Pane::Split,
            Some("window") => Pane::Window,
            _ => Pane::Current,
        }
    }
}

/// The actions Scoria acts on itself. No plugin may list one of them
/// (`scoria_plugin::RESERVED_ACTIONS` holds these and Obsidian's others).
#[cfg(test)]
pub const BUILT_IN: &[&str] = &["open", "new", "search", "daily", "unique", "choose-vault"];

impl Uri {
    /// The `vault` parameter, which names a vault by its folder name or by
    /// its id in the machine's list. A second `scoria` reads it to decide
    /// which window to hand the URI to.
    pub fn vault(&self) -> Option<&str> {
        match self {
            Uri::Open { vault, .. }
            | Uri::New { vault, .. }
            | Uri::Search { vault, .. }
            | Uri::Daily { vault }
            | Uri::Unique { vault, .. }
            | Uri::Other { vault, .. } => vault.as_deref(),
            Uri::ChooseVault => None,
        }
    }
}

/// Parses an `obsidian://` (or `scoria://`) URI, or says why it could not.
pub fn parse(uri: &str) -> Result<Uri, String> {
    let trimmed = uri.trim();
    let rest = trimmed
        .strip_prefix("obsidian://")
        .or_else(|| trimmed.strip_prefix("scoria://"))
        .ok_or_else(|| format!("not an obsidian:// URI: {}", shown_start(uri, 120)))?;
    let (action, query) = match rest.split_once('?') {
        Some((action, query)) => (action, query),
        None => (rest, ""),
    };
    let as_written = action.trim_end_matches('/');
    let action = as_written.to_ascii_lowercase();
    // Obsidian 1.15.1 took `unique` and `choose-vault` only as written:
    // `obsidian://UNIQUE` and `obsidian://Choose-Vault` were "Unrecognized
    // URI action". The four older actions keep the leniency they had.
    let exact = as_written == action;
    let written: Vec<(String, String)> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (decode(k), decode(v)),
            None => (decode(p), String::new()),
        })
        .collect();
    let params: Vec<(String, String)> = written
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
        .collect();
    let get = |name: &str| -> Option<String> {
        params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let flag = |name: &str| -> bool { params.iter().any(|(k, _)| k == name) };
    Ok(match action.as_str() {
        "open" => Uri::Open {
            vault: get("vault"),
            file: get("file"),
            path: get("path"),
        },
        "new" => Uri::New {
            vault: get("vault"),
            name: get("name").or_else(|| get("file")),
            path: get("path"),
            content: get("content"),
            silent: flag("silent"),
            append: flag("append"),
            prepend: flag("prepend"),
            overwrite: flag("overwrite"),
        },
        "search" => Uri::Search {
            vault: get("vault"),
            query: get("query"),
        },
        "daily" => Uri::Daily {
            vault: get("vault"),
        },
        "unique" if exact => Uri::Unique {
            vault: get("vault"),
            content: get("content"),
            clipboard: flag("clipboard"),
            silent: flag("silent"),
            pane: Pane::named(get("panetype").as_deref()),
        },
        "choose-vault" if exact => Uri::ChooseVault,
        // One of those two in another case is said back as written, the
        // way Obsidian names it ("Unrecognized URI action: UNIQUE").
        "unique" | "choose-vault" => Uri::Other {
            vault: get("vault"),
            action: as_written.to_string(),
            params: written,
        },
        _ => Uri::Other {
            vault: get("vault"),
            action,
            params: written,
        },
    })
}

/// What a URI whose action is nobody's says. The action is somebody else's
/// writing, of any length and with anything in it: its start is shown, a
/// control or direction character as its number.
pub fn unknown_action(action: &str) -> String {
    format!("unknown obsidian:// action: {}", shown_start(action, 64))
}

/// What an `open` link says when no note has the name it gives, and a `new`
/// link when the note it would write has unsaved edits or cannot be made.
/// The name, the path and whatever of them the error repeats are the
/// link's writing, shown as an action's is.
pub fn no_note(name: &str) -> String {
    format!("no note named {}", shown_start(name, 64))
}

pub fn unsaved(path: &str) -> String {
    format!("{} has unsaved edits", shown_start(path, 64))
}

pub fn not_made(error: &str) -> String {
    shown_start(error, 300)
}

/// What a `unique` link says when no note could be made for it. The error
/// names the folder `zk-prefixer.json` gives, which is the vault's writing
/// and no more to be trusted on a terminal than the link's.
pub fn no_unique_note(error: &str) -> String {
    shown_start(error, 300)
}

/// Percent-decoding, with `+` left alone: Obsidian's help encodes a space
/// as `%20`, and a `+` in a note's name is a `+`.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // Two hex digits and nothing else: `from_str_radix` would take a
        // sign for the first (`%+A` as a line feed), and a slice of the
        // text cut inside a character of more than one byte panics.
        if let (b'%', Some(&[high, low])) = (bytes[i], bytes.get(i + 1..i + 3)) {
            let digit = |b: u8| (b as char).to_digit(16);
            if let (Some(high), Some(low)) = (digit(high), digit(low)) {
                out.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `vault` names this vault: its folder name, compared without
/// regard to case the way every other name is.
pub fn names_vault(vault: Option<&str>, vault_name: &str) -> bool {
    match vault {
        None => true,
        Some(v) => v.eq_ignore_ascii_case(vault_name),
    }
}

/// What `workspace:copy-url` ("Copy Obsidian URL for current file") puts
/// on the clipboard for the vault-relative `path` in the vault folder
/// `vault_name`: `obsidian://open?vault=<name>&file=<path>`, both values
/// encoded the way JavaScript's `encodeURIComponent` encodes them, and the
/// path's `.md` dropped while any other extension stays (Obsidian 1.15.0,
/// `tools/obsidian-probe/results/2026-11-09-app-window-commands.json`).
/// The scheme is Obsidian's own: the URL is for pasting where Obsidian, or
/// a Scoria registered for the scheme, will open it.
pub fn open_url(vault_name: &str, path: &str) -> String {
    let file = path.strip_suffix(".md").unwrap_or(path);
    format!(
        "obsidian://open?vault={}&file={}",
        encode_component(vault_name),
        encode_component(file)
    )
}

/// `encodeURIComponent`: every byte of the UTF-8 text escaped as `%XX` in
/// upper-case hex, bar the letters, the digits and `-_.!~*'()`.
pub fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe's three files in the vault folder `Probe Vault`.
    #[test]
    fn the_copied_url_encodes_both_parts_and_drops_only_md() {
        assert_eq!(
            open_url("Probe Vault", "Sub/My Note.md"),
            "obsidian://open?vault=Probe%20Vault&file=Sub%2FMy%20Note"
        );
        assert_eq!(
            open_url("Probe Vault", "Sub/Caf\u{e9} & Bar #2.md"),
            "obsidian://open?vault=Probe%20Vault&file=Sub%2FCaf%C3%A9%20%26%20Bar%20%232"
        );
        assert_eq!(
            open_url("Probe Vault", "Note A.md"),
            "obsidian://open?vault=Probe%20Vault&file=Note%20A"
        );
        assert_eq!(
            open_url("Probe Vault", "img/pic.png"),
            "obsidian://open?vault=Probe%20Vault&file=img%2Fpic.png"
        );
    }

    #[test]
    fn encoding_a_component_leaves_what_encode_uri_component_leaves() {
        assert_eq!(encode_component("aZ09-_.!~*'()"), "aZ09-_.!~*'()");
        assert_eq!(encode_component("a+b=c?d/e%f"), "a%2Bb%3Dc%3Fd%2Fe%25f");
        assert_eq!(encode_component("\u{1f525}"), "%F0%9F%94%A5");
        // What the URL is built from reads back through the parser.
        let url = open_url("my vault", "Daily/2026-11-09 #3.md");
        assert_eq!(
            parse(&url).unwrap(),
            Uri::Open {
                vault: Some("my vault".into()),
                file: Some("Daily/2026-11-09 #3".into()),
                path: None,
            }
        );
    }

    #[test]
    fn open_takes_a_file_or_a_path_and_decodes_percent_escapes() {
        assert_eq!(
            parse("obsidian://open?vault=my%20vault&file=Daily%20notes%2F2026-11-02").unwrap(),
            Uri::Open {
                vault: Some("my vault".into()),
                file: Some("Daily notes/2026-11-02".into()),
                path: None,
            }
        );
        assert_eq!(
            parse("obsidian://open?path=Rocks%2FBasalt.md").unwrap(),
            Uri::Open {
                vault: None,
                file: None,
                path: Some("Rocks/Basalt.md".into()),
            }
        );
        // A `+` is itself, and an empty value is no value.
        assert_eq!(
            parse("obsidian://open?file=a+b&vault=").unwrap(),
            Uri::Open {
                vault: None,
                file: Some("a+b".into()),
                path: None,
            }
        );
    }

    #[test]
    fn new_carries_its_content_and_flags() {
        let uri =
            parse("obsidian://new?vault=v&name=Ideas&content=Hello%0Aworld&append&silent").unwrap();
        assert_eq!(
            uri,
            Uri::New {
                vault: Some("v".into()),
                name: Some("Ideas".into()),
                path: None,
                content: Some("Hello\nworld".into()),
                silent: true,
                append: true,
                prepend: false,
                overwrite: false,
            }
        );
        // `file` is the older spelling of `name`.
        assert!(matches!(
            parse("obsidian://new?file=Later").unwrap(),
            Uri::New { name: Some(n), .. } if n == "Later"
        ));
    }

    /// `unique` reads what Obsidian 1.15.1 acted on and nothing else: the
    /// content or the clipboard, `silent`, and `paneType` in any case of
    /// its key. What `new` would take as a name or as a way into a note
    /// that exists is not kept at all.
    #[test]
    fn unique_keeps_content_clipboard_silent_and_the_pane() {
        assert_eq!(
            parse("obsidian://unique").unwrap(),
            Uri::Unique {
                vault: None,
                content: None,
                clipboard: false,
                silent: false,
                pane: Pane::Current,
            }
        );
        assert_eq!(
            parse("obsidian://unique?vault=Rocks&content=Hello%0Aworld&silent&paneType=tab")
                .unwrap(),
            Uri::Unique {
                vault: Some("Rocks".into()),
                content: Some("Hello\nworld".into()),
                clipboard: false,
                silent: true,
                pane: Pane::Tab,
            }
        );
        // `clipboard` with or without a value, beside a `content`.
        for uri in [
            "obsidian://unique?clipboard&content=TYPED",
            "obsidian://unique?clipboard=true&content=TYPED",
        ] {
            assert!(
                matches!(
                    parse(uri).unwrap(),
                    Uri::Unique {
                        clipboard: true,
                        ..
                    }
                ),
                "{uri}"
            );
        }
        let pane = |uri: &str| match parse(uri).unwrap() {
            Uri::Unique { pane, .. } => pane,
            other => panic!("{other:?}"),
        };
        assert_eq!(pane("obsidian://unique?paneType=split"), Pane::Split);
        assert_eq!(pane("obsidian://unique?panetype=window"), Pane::Window);
        assert_eq!(pane("obsidian://unique?paneType=bogus"), Pane::Current);
        assert_eq!(pane("obsidian://unique?paneType=true"), Pane::Current);
        assert_eq!(pane("obsidian://unique?paneType="), Pane::Current);
        // Nothing of these reaches the action.
        assert_eq!(
            parse(
                "obsidian://unique?name=Named&file=Home&path=Sub%2FP.md&append&prepend&overwrite"
            )
            .unwrap(),
            parse("obsidian://unique").unwrap()
        );
        assert_eq!(
            parse("obsidian://unique?vault=x").unwrap().vault(),
            Some("x")
        );
        // The folder's name in the error is shown as a link's words are.
        let said = no_unique_note(&format!(
            "Failed to create unique note. Folder \u{201c}a\u{202e}b\n{}\u{201d} not found.",
            "x".repeat(10_000)
        ));
        assert!(said.starts_with(
            "Failed to create unique note. Folder \u{201c}a\u{2039}U+202E\u{203a}b\u{2039}U+000A\u{203a}xxx"
        ));
        assert_eq!(said.chars().count(), 301);
    }

    /// `choose-vault` is the chooser whatever the link carries: no `vault`
    /// is read out of it, so no window refuses it and it is routed to the
    /// window used last, as a launch naming no vault is.
    #[test]
    fn choose_vault_carries_nothing() {
        for uri in [
            "obsidian://choose-vault",
            "obsidian://choose-vault/",
            "scoria://choose-vault?vault=Rocks",
            "obsidian://choose-vault?vault=no-such-vault&content=x&paneType=tab&file=Home",
        ] {
            let parsed = parse(uri).unwrap();
            assert_eq!(parsed, Uri::ChooseVault, "{uri}");
            assert_eq!(parsed.vault(), None, "{uri}");
        }
        // Only that spelling, in that case, as Obsidian took it: anything
        // else is another action, which nobody has.
        for uri in [
            "obsidian://choose_vault",
            "obsidian://choosevault",
            "obsidian://Choose-Vault",
            "obsidian://UNIQUE?content=x",
        ] {
            assert!(matches!(parse(uri).unwrap(), Uri::Other { .. }), "{uri}");
        }
        assert!(matches!(
            parse("obsidian://UNIQUE").unwrap(),
            Uri::Other { action, .. } if action == "UNIQUE"
        ));
    }

    #[test]
    fn search_daily_and_the_refusals() {
        assert_eq!(
            parse("obsidian://search?query=tag%3A%23rock").unwrap(),
            Uri::Search {
                vault: None,
                query: Some("tag:#rock".into()),
            }
        );
        assert_eq!(
            parse("obsidian://daily?vault=x").unwrap(),
            Uri::Daily {
                vault: Some("x".into())
            }
        );
    }

    /// An action that is none of the four is kept for a plugin: its
    /// parameters as written, where the four's keys are folded.
    #[test]
    fn another_action_keeps_its_parameters_as_written() {
        assert_eq!(
            parse("obsidian://Hook-Get-Address/").unwrap(),
            Uri::Other {
                action: "hook-get-address".into(),
                vault: None,
                params: Vec::new(),
            }
        );
        let uri = parse("scoria://clip?Vault=Rocks&Title=a%20b&title=c&flag&x=1%3D2&=y&%00=z");
        let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            (pairs.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            uri.unwrap(),
            Uri::Other {
                action: "clip".into(),
                vault: Some("Rocks".into()),
                params: pairs(&[
                    ("Vault", "Rocks"),
                    ("Title", "a b"),
                    ("title", "c"),
                    ("flag", ""),
                    ("x", "1=2"),
                    ("", "y"),
                    ("\0", "z"),
                ]),
            }
        );
        assert_eq!(parse("obsidian://clip?vault=x").unwrap().vault(), Some("x"));
        // Nothing is read as an action that is not one of Scoria's.
        for action in BUILT_IN {
            assert!(!matches!(
                parse(&format!("obsidian://{action}")).unwrap(),
                Uri::Other { .. }
            ));
        }
        assert_eq!(unknown_action("clip"), "unknown obsidian:// action: clip");
        assert_eq!(unknown_action(&"é".repeat(10_000)).chars().count(), 93);
        assert_eq!(
            unknown_action("a\u{202e}b\u{7}"),
            "unknown obsidian:// action: a‹U+202E›b‹U+0007›"
        );
        // What a failed `open` or `new` says of the link's own words.
        let name = format!("a\u{202e}b\n{}", "x".repeat(10_000));
        let said = no_note(&name);
        assert!(said.starts_with("no note named a‹U+202E›b‹U+000A›xxx"));
        assert_eq!(said.chars().count(), "no note named ".len() + 65);
        assert_eq!(
            unsaved("a\u{1b}[2J.md"),
            "a‹U+001B›[2J.md has unsaved edits"
        );
        let said = not_made(&format!("cannot create \u{202e}{}", "x".repeat(10_000)));
        assert!(said.starts_with("cannot create ‹U+202E›xxx"));
        assert_eq!(said.chars().count(), 301);
        assert_eq!(
            parse("obsidian:/\u{202e}open\nx").unwrap_err(),
            "not an obsidian:// URI: obsidian:/‹U+202E›open‹U+000A›x"
        );
    }

    /// An action is named one way: the text between `//` and `?`, in any
    /// case, with or without slashes after it. No other spelling comes out
    /// as an action a manifest could list or as one of Scoria's own, so
    /// none reaches a plugin or passes for `open`.
    #[test]
    fn only_the_plain_spelling_names_an_action() {
        let action = |uri: &str| match parse(uri) {
            Ok(Uri::Other { action, .. }) => Some(action),
            Ok(_) => Some("one of Scoria's".to_string()),
            Err(_) => None,
        };
        for clip in [
            "obsidian://clip",
            "scoria://clip",
            "obsidian://CLIP?x=1",
            "obsidian://Clip/",
            "obsidian://clip///?a",
            "  obsidian://clip\n",
            "obsidian://clip?action=open&ACTION=search",
            "obsidian://clip?x=1#fragment",
        ] {
            assert_eq!(action(clip).as_deref(), Some("clip"), "{clip}");
        }
        // What a manifest may list (`scoria_plugin`'s `valid_action`).
        let listable = |action: &str| {
            !action.is_empty()
                && (action.bytes())
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
        };
        for other in [
            "obsidian://user@clip",
            "obsidian://user:pw@clip/",
            "obsidian://clip:80",
            "obsidian://clip#fragment",
            "obsidian://clip#fragment?x=1",
            "obsidian:///clip",
            "obsidian://x/clip",
            "obsidian://clip/x",
            "obsidian://%63lip",
            "obsidian://clip%20",
            "obsidian://clip%00",
            "obsidian://clip\0",
            "obsidian://clip ?x=1",
            "obsidian://c\u{200b}lip",
            "obsidian://\u{ff43}lip",
            "obsidian://cl\u{131}p",
            "obsidian://clip\u{301}",
            "obsidian://\u{202e}clip",
            "obsidian://ope%6E?file=x",
            "obsidian://open%20?file=x",
            "obsidian://\u{ff4f}pen?file=x",
            "obsidian://open\u{200d}?file=x",
            "obsidian://new.?name=x",
            "obsidian://",
            "obsidian://?action=clip",
            "obsidian://?clip",
        ] {
            let read = action(other).expect(other);
            assert!(!listable(&read), "{other}: {read:?}");
        }
        // And these are no URI of Scoria's at all.
        for none in [
            "OBSIDIAN://clip",
            "Obsidian://clip",
            "obsidian:clip",
            "obsidian:/clip",
            "obsidian-x://clip",
            "xobsidian://clip",
            "https://obsidian://clip",
            "\u{202e}obsidian://clip",
        ] {
            assert_eq!(action(none), None, "{none}");
        }
    }

    /// A link is anybody's bytes: an escape that is not two hex digits is
    /// left as written, wherever it stands, and bytes that are no UTF-8
    /// come out as the replacement character.
    #[test]
    fn an_escape_that_is_not_one_is_left_as_written() {
        for (written, decoded) in [
            ("a%20b", "a b"),
            ("%41", "A"),
            ("%4", "%4"),
            ("%", "%"),
            ("%zz", "%zz"),
            ("%+A", "%+A"),
            ("%-1", "%-1"),
            // The second "digit" is the first byte of a two-byte character.
            ("%a\u{e9}", "%a\u{e9}"),
            ("%\u{e9}", "%\u{e9}"),
            ("x%\u{1f600}", "x%\u{1f600}"),
            ("%00", "\0"),
            ("%ff", "\u{fffd}"),
            ("%c0%af", "\u{fffd}\u{fffd}"),
            ("%e2%9c%93", "\u{2713}"),
            ("a+b", "a+b"),
            ("%2520", "%20"),
        ] {
            assert_eq!(decode(written), decoded, "{written}");
        }
        // And so a link with such an escape is read, not a crash.
        assert!(parse("obsidian://open?file=%a\u{e9}").is_ok());
        assert!(parse("obsidian://clip?%\u{e9}=%f\u{e9}").is_ok());
    }

    /// Every action Scoria acts on is one a plugin is refused.
    #[cfg(feature = "plugins")]
    #[test]
    fn no_plugin_may_list_an_action_of_scorias_own() {
        for action in BUILT_IN {
            assert!(scoria_plugin::RESERVED_ACTIONS.contains(action), "{action}");
        }
    }

    #[test]
    fn scoria_is_the_same_scheme_under_its_own_name() {
        assert_eq!(
            parse("scoria://open?vault=rocks&file=Basalt").unwrap(),
            parse("obsidian://open?vault=rocks&file=Basalt").unwrap()
        );
        assert!(parse("https://obsidian.md/open?file=Basalt").is_err());
    }

    #[test]
    fn the_vault_parameter_is_readable_for_routing() {
        assert_eq!(
            parse("obsidian://open?vault=rocks&file=Basalt")
                .unwrap()
                .vault(),
            Some("rocks")
        );
        assert_eq!(
            parse("obsidian://daily?vault=x").unwrap().vault(),
            Some("x")
        );
        assert_eq!(parse("obsidian://open?file=Basalt").unwrap().vault(), None);
        assert!(parse("https://example.invalid").is_err());
        assert!(names_vault(None, "Any"));
        assert!(names_vault(Some("demo"), "Demo"));
        assert!(!names_vault(Some("other"), "Demo"));
    }
}
