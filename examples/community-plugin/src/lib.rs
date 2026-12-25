//! The sample plugin: four commands, a `chart` fence, a settings tab, two
//! event handlers, menu rows, a suggest modal and a link.
//!
//! - *Count words* reads the active note and posts a notice.
//! - *Append a line* changes the active note through its editor.
//! - *Count words in the vault* reads every note, and keeps the last total in
//!   the plugin's `data.json` to say how it moved.
//! - A ` ```chart ` fence of `label: value` lines is drawn as a table of bars.
//! - The settings tab holds the commands' options, kept in `data.json` too.
//! - When files come, go or move, it counts the vault's notes again, keeps
//!   the number in `data.json` beside the options and says how it moved.
//! - When another note becomes the active one it posts that note's count,
//!   if the settings tab says to.
//! - A note's file menu has a *Count words* row, and the editor's menu a
//!   *Count words in selection* row while text is selected.
//! - *Count words in a note...* opens a suggest modal of the vault's notes
//!   and counts the one chosen.
//! - The link `obsidian://example-count?path=<note>` (or `scoria://`), from
//!   a browser or another program, counts that note, once the person has
//!   said the link may run the plugin.
//!
//! The package `scoria:plugin` has a world for each optional export
//! (`plugin-settings`, `plugin-events`, `plugin-workspace-events`,
//! `plugin-menus`, `plugin-suggest`, `plugin-protocol-handler`, and
//! `plugin-events-settings` for the first two), and `plugin` for none.
//! This plugin has all of them, so it writes its own world below: `plugin`
//! included, and each interface it has exported (or imported, for
//! `suggest`). Scoria cannot tell it from a world of the package's.

wit_bindgen::generate!({
    inline: "
        package scoria:example-plugin;
        world example {
            include scoria:plugin/plugin@0.1.0;
            export scoria:plugin/events@0.1.0;
            export scoria:plugin/workspace-events@0.1.0;
            export scoria:plugin/settings@0.1.0;
            export scoria:plugin/menus@0.1.0;
            import scoria:plugin/suggest@0.1.0;
            export scoria:plugin/suggest-handler@0.1.0;
            export scoria:plugin/protocol-handler@0.1.0;
        }
    ",
    path: "../../crates/scoria-plugin/wit",
    world: "scoria:example-plugin/example",
    // The interfaces are the package's, not this world's: the macro binds
    // another package's interfaces only when told to.
    generate_all,
});

use exports::scoria::plugin::events::{self, Event};
use exports::scoria::plugin::menus::{self, MenuItem, Target};
use exports::scoria::plugin::protocol_handler;
use exports::scoria::plugin::settings::{
    ButtonComponent, Control, DropdownComponent, DropdownOption, Guest as SettingsGuest, Setting,
    SliderComponent, TextComponent, Value,
};
use exports::scoria::plugin::suggest_handler;
use exports::scoria::plugin::workspace_events::{self, WorkspaceEvent};
use scoria::plugin::suggest::{self, SuggestModal, Suggestion};
use scoria::plugin::{data, vault, workspace};

struct Example;

fn command(id: &str, name: &str) -> Command {
    Command {
        id: id.into(),
        name: name.into(),
        has_check: true,
    }
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

// ----- data.json ---------------------------------------------------------------
//
// One flat JSON object, written by `Options::json` and read back by `raw`.
// A plugin with more to keep would bring a JSON crate; this one stays small.

const DEFAULT_LINE: &str = "Appended by the example plugin.";

/// What the plugin keeps: the settings tab's values, the last vault total and
/// the number of notes its event handler last counted. The tab, the commands
/// and the handler all read the whole object and write the whole object, so
/// none of them loses what another keeps there.
struct Options {
    /// Count characters rather than words.
    characters: bool,
    reading_time: bool,
    /// Post a note's count when it becomes the active one.
    count_on_open: bool,
    words_per_minute: usize,
    appended_line: String,
    last_total: Option<usize>,
    /// The vault's notes as the event handler last counted them.
    notes: Option<usize>,
}

/// The token after `"key":` in the object: a string with its quotes, or a
/// bare word.
fn raw<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let rest = json.split_once(&format!("\"{key}\""))?.1.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if let Some(body) = rest.strip_prefix('"') {
        let mut escaped = false;
        for (at, c) in body.char_indices() {
            match c {
                '\\' if !escaped => escaped = true,
                '"' if !escaped => return Some(&rest[..at + 2]),
                _ => escaped = false,
            }
        }
        return None;
    }
    let end = rest.find([',', '}', '\n']).unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A string token without its quotes and escapes.
fn unquoted(token: &str) -> Option<String> {
    let body = token.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
    Some(out)
}

impl Options {
    /// The options `data.json` holds; a key it lacks is at its default.
    fn load() -> Result<Options, String> {
        let json = data::load()?.unwrap_or_default();
        let number = |key: &str| raw(&json, key).and_then(|n| n.parse::<usize>().ok());
        Ok(Options {
            characters: raw(&json, "unit") == Some("\"characters\""),
            reading_time: raw(&json, "readingTime") == Some("true"),
            count_on_open: raw(&json, "countOnOpen") == Some("true"),
            words_per_minute: number("wordsPerMinute").unwrap_or(200).clamp(100, 400),
            appended_line: raw(&json, "appendedLine")
                .and_then(unquoted)
                .unwrap_or_else(|| DEFAULT_LINE.into()),
            last_total: number("lastTotal"),
            notes: number("notes"),
        })
    }

    fn save(&self) -> Result<(), String> {
        let mut json = format!(
            "{{\n  \"unit\": {},\n  \"readingTime\": {},\n  \"countOnOpen\": {},\n  \"wordsPerMinute\": {},\n  \"appendedLine\": {}",
            quoted(self.unit()),
            self.reading_time,
            self.count_on_open,
            self.words_per_minute,
            quoted(&self.appended_line)
        );
        if let Some(total) = self.last_total {
            json.push_str(&format!(",\n  \"lastTotal\": {total}"));
        }
        if let Some(notes) = self.notes {
            json.push_str(&format!(",\n  \"notes\": {notes}"));
        }
        json.push_str("\n}");
        data::save(&json)
    }

    fn unit(&self) -> &'static str {
        if self.characters {
            "characters"
        } else {
            "words"
        }
    }

    fn count(&self, text: &str) -> usize {
        if self.characters {
            text.chars().count()
        } else {
            words(text)
        }
    }
}

/// `label: value` lines as a Markdown table with a bar per row, scaled so
/// the largest value is 20 blocks wide.
fn chart(source: &str) -> Result<String, String> {
    let mut rows = Vec::new();
    for (n, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (label, value) = line
            .rsplit_once(':')
            .ok_or_else(|| format!("line {}: expected `label: value`", n + 1))?;
        let value: f64 = value
            .trim()
            .parse()
            .map_err(|_| format!("line {}: {:?} is not a number", n + 1, value.trim()))?;
        if value < 0.0 || !value.is_finite() {
            return Err(format!("line {}: a bar cannot be {value}", n + 1));
        }
        rows.push((label.trim().replace('|', "\\|"), value));
    }
    if rows.is_empty() {
        return Err("no `label: value` lines to chart".into());
    }
    let max = rows.iter().map(|(_, v)| *v).fold(0.0, f64::max);
    let mut out = String::from("| Label | Value | |\n| --- | ---: | --- |\n");
    for (label, value) in rows {
        let blocks = if max > 0.0 {
            (value / max * 20.0).round() as usize
        } else {
            0
        };
        let bar = match blocks {
            0 => String::new(),
            n => format!("`{}`", "█".repeat(n)),
        };
        out.push_str(&format!("| {label} | {value} | {bar} |\n"));
    }
    Ok(out)
}

impl Guest for Example {
    fn commands() -> Vec<Command> {
        vec![
            command("count-words", "Count words"),
            command("append-line", "Append a line"),
            command("count-vault-words", "Count words in the vault"),
            command("count-note-words", "Count words in a note..."),
        ]
    }

    fn check(id: String, active_path: Option<String>) -> bool {
        match id.as_str() {
            "count-words" | "append-line" => active_path.is_some_and(|p| p.ends_with(".md")),
            "count-vault-words" | "count-note-words" => true,
            _ => false,
        }
    }

    fn run(id: String, active_path: Option<String>) -> Result<(), String> {
        let mut options = Options::load()?;
        match id.as_str() {
            "count-words" => {
                let path = active_path.ok_or("no active note")?;
                let text = vault::read(&path)?;
                let mut notice = format!("{path}: {} {}", options.count(&text), options.unit());
                if options.reading_time {
                    let minutes = words(&text).div_ceil(options.words_per_minute);
                    notice.push_str(&format!(", about {minutes} min to read"));
                }
                workspace::notice(&notice);
                Ok(())
            }
            "append-line" => {
                let path = active_path.ok_or("no active note")?;
                let mut next = vault::read(&path)?;
                if !next.ends_with('\n') {
                    next.push('\n');
                }
                next.push_str(&options.appended_line);
                next.push('\n');
                vault::modify(&path, &next)?;
                workspace::notice(&format!("Appended a line to {path}"));
                Ok(())
            }
            "count-vault-words" => {
                let mut total = 0;
                let mut notes = 0;
                for file in vault::files()? {
                    if file.path.ends_with(".md") {
                        total += options.count(&vault::read(&file.path)?);
                        notes += 1;
                    }
                }
                let change = match options.last_total {
                    Some(before) if before <= total => {
                        format!(", {} more than last time", total - before)
                    }
                    Some(before) => format!(", {} fewer than last time", before - total),
                    None => String::new(),
                };
                options.last_total = Some(total);
                options.save()?;
                workspace::notice(&format!(
                    "{total} {} in {notes} notes{change}",
                    options.unit()
                ));
                Ok(())
            }
            // The notes are listed now and the count is made when one is
            // chosen, in `suggest_handler::Guest::choose` below.
            "count-note-words" => {
                let mut items: Vec<Suggestion> = vault::files()?
                    .into_iter()
                    .filter(|file| file.path.ends_with(".md"))
                    .map(|file| Suggestion {
                        text: file.path.trim_end_matches(".md").to_string(),
                        id: file.path,
                    })
                    .collect();
                items.truncate(10_000);
                suggest::open(&SuggestModal {
                    id: "count-note".into(),
                    placeholder: "Count the words of...".into(),
                    empty_state_text: "No notes match.".into(),
                    items,
                })
            }
            other => Err(format!("unknown command {other}")),
        }
    }

    fn code_blocks() -> Vec<String> {
        vec!["chart".into()]
    }

    fn process(language: String, source: String, _path: String) -> Result<String, String> {
        match language.as_str() {
            "chart" => chart(&source),
            other => Err(format!("unknown language {other}")),
        }
    }
}

// ----- the settings tab --------------------------------------------------------
//
// `display` describes the rows and Scoria draws them; `change` is told which
// row's control was used and what it holds now. Scoria asks `display` again
// after every change, so a row can come and go with another's value.

fn heading(name: &str) -> Setting {
    Setting {
        heading: true,
        ..row("", name, "", Control::None)
    }
}

fn row(id: &str, name: &str, desc: &str, control: Control) -> Setting {
    Setting {
        id: id.into(),
        name: name.into(),
        desc: desc.into(),
        heading: false,
        disabled: false,
        control,
    }
}

impl SettingsGuest for Example {
    fn display() -> Vec<Setting> {
        // A `data.json` that cannot be read shows the defaults.
        let options = Options::load().unwrap_or(Options {
            characters: false,
            reading_time: false,
            count_on_open: false,
            words_per_minute: 200,
            appended_line: DEFAULT_LINE.into(),
            last_total: None,
            notes: None,
        });
        let units = ["words", "characters"].map(|unit| DropdownOption {
            value: unit.into(),
            display: format!("{}{}", unit[..1].to_uppercase(), &unit[1..]),
        });
        let mut rows = vec![
            heading("Counting"),
            row(
                "unit",
                "Count",
                "What Count words and Count words in the vault count.",
                Control::Dropdown(DropdownComponent {
                    options: units.to_vec(),
                    value: options.unit().into(),
                }),
            ),
            row(
                "readingTime",
                "Show reading time",
                "Add how long the note takes to read to Count words.",
                Control::Toggle(options.reading_time),
            ),
        ];
        // Shown only while the toggle above is on.
        if options.reading_time {
            rows.push(row(
                "wordsPerMinute",
                "Reading speed",
                "Words read in a minute.",
                Control::Slider(SliderComponent {
                    min: 100.0,
                    max: 400.0,
                    step: 25.0,
                    value: options.words_per_minute as f64,
                }),
            ));
        }
        rows.push(row(
            "countOnOpen",
            "Count when a note opens",
            "Post a note's count when it becomes the active one.",
            Control::Toggle(options.count_on_open),
        ));
        rows.push(heading("Append a line"));
        rows.push(row(
            "appendedLine",
            "Line",
            "What Append a line adds to the end of the active note.",
            Control::Text(TextComponent {
                value: options.appended_line.clone(),
                placeholder: DEFAULT_LINE.into(),
            }),
        ));
        rows.push(heading("Vault total"));
        rows.push(Setting {
            disabled: options.last_total.is_none(),
            ..row(
                "forgetTotal",
                "Last total",
                &match options.last_total {
                    Some(total) => format!("{total} {} when last counted.", options.unit()),
                    None => "The vault has not been counted yet.".into(),
                },
                Control::Button(ButtonComponent {
                    text: "Forget".into(),
                    cta: false,
                    warning: true,
                }),
            )
        });
        rows
    }

    fn change(id: String, value: Value) -> Result<(), String> {
        let mut options = Options::load()?;
        match (id.as_str(), value) {
            ("unit", Value::Dropdown(unit)) => {
                let characters = unit == "characters";
                // A total in the other unit is nothing to compare with.
                if characters != options.characters {
                    options.last_total = None;
                }
                options.characters = characters;
            }
            ("readingTime", Value::Toggle(on)) => options.reading_time = on,
            ("countOnOpen", Value::Toggle(on)) => options.count_on_open = on,
            ("wordsPerMinute", Value::Slider(speed)) => options.words_per_minute = speed as usize,
            ("appendedLine", Value::Text(line)) => {
                options.appended_line = if line.trim().is_empty() {
                    DEFAULT_LINE.into()
                } else {
                    line
                }
            }
            ("forgetTotal", Value::Click) => {
                options.last_total = None;
                workspace::notice("Forgot the last vault total");
            }
            (other, _) => return Err(format!("unknown setting {other}")),
        }
        options.save()
    }
}

/// The manifest lists `create`, `delete`, `rename` and `resolved`: the events
/// after which the vault may hold another number of notes. An event says that
/// something happened, at least once; what is true now is in the vault, so
/// the handler counts rather than adding and subtracting. `resolved` arrives
/// once when the plugin loads, which is when changes made while Scoria was
/// closed are caught up with.
impl events::Guest for Example {
    fn handle(batch: Vec<Event>) -> Result<(), String> {
        let notes = vault::files()?
            .iter()
            .filter(|file| file.path.ends_with(".md"))
            .count();
        let mut options = Options::load()?;
        let before = options.notes.replace(notes);
        if before == Some(notes) {
            return Ok(());
        }
        options.save()?;
        // Say so when a file came or went while the plugin watched, not when
        // it only caught up.
        // (`rescan` is the host saying events were lost; the count above is
        // made from the vault each time, so there is nothing to make again.)
        let watched = batch
            .iter()
            .any(|e| !matches!(e, Event::Resolved | Event::Rescan));
        if let (Some(before), true) = (before, watched) {
            workspace::notice(&format!("{notes} notes in the vault (was {before})"));
        }
        Ok(())
    }
}

/// The manifest lists `file-open` as well, a workspace event, which has a
/// handler of its own: the active file is another one, or none. The batch
/// may hold several, the user having gone through notes faster than they
/// were told; the last is the note on screen now, and the only one counted.
/// (`rescan` says events were lost; nothing is kept from them here.)
impl workspace_events::Guest for Example {
    fn handle(batch: Vec<WorkspaceEvent>) -> Result<(), String> {
        let opened = batch.iter().rev().find_map(|event| match event {
            WorkspaceEvent::FileOpen(file) => Some(file.as_deref()),
            _ => None,
        });
        let Some(Some(path)) = opened else {
            return Ok(());
        };
        if !path.ends_with(".md") || !Options::load()?.count_on_open {
            return Ok(());
        }
        count_note(path)
    }
}

/// The note's count, in the unit the settings tab chose, as a notice.
fn count_note(path: &str) -> Result<(), String> {
    let options = Options::load()?;
    let text = vault::read(path)?;
    workspace::notice(&format!(
        "{path}: {} {}",
        options.count(&text),
        options.unit()
    ));
    Ok(())
}

/// Rows in the file menu of a note and in the editor's menu over a
/// selection. Scoria asks as the menu opens, and only about what the
/// manifest lets the plugin read (here `readVault`: every file); the rows
/// change nothing until one is clicked.
impl menus::Guest for Example {
    fn items(target: Target) -> Vec<MenuItem> {
        let row = |id: &str, title: &str| MenuItem {
            id: id.into(),
            title: title.into(),
            icon: "sigma".into(),
            section: "action".into(),
            disabled: false,
            checked: false,
        };
        match target {
            Target::File(file) if !file.folder && file.path.ends_with(".md") => {
                vec![row("count-words", "Count words")]
            }
            Target::Editor(editor) if !editor.selection.is_empty() => {
                vec![MenuItem {
                    section: "selection".into(),
                    ..row("count-selection", "Count words in selection")
                }]
            }
            _ => Vec::new(),
        }
    }

    fn click(target: Target, id: String) -> Result<(), String> {
        match (target, id.as_str()) {
            (Target::File(file), "count-words") => count_note(&file.path),
            (Target::Editor(editor), "count-selection") => {
                let options = Options::load()?;
                workspace::notice(&format!(
                    "Selection: {} {}",
                    options.count(&editor.selection),
                    options.unit()
                ));
                Ok(())
            }
            (_, other) => Err(format!("unknown menu row {other}")),
        }
    }
}

/// The note chosen in *Count words in a note...*'s modal.
impl suggest_handler::Guest for Example {
    fn choose(modal: String, item: String) -> Result<(), String> {
        match modal.as_str() {
            "count-note" => count_note(&item),
            other => Err(format!("unknown modal {other}")),
        }
    }
}

/// `obsidian://example-count?path=Folder/Note.md`: the manifest lists the
/// action under `protocolHandlers`, and Scoria asks the person before this
/// is called. The link is somebody else's writing, a web page's perhaps, so
/// the handler takes from it only what it knows what to do with: one path,
/// which `vault.read` refuses unless it is a file of the vault. It reads
/// and changes nothing.
impl protocol_handler::Guest for Example {
    fn handle(action: String, params: Vec<(String, String)>) -> Result<(), String> {
        if action != "example-count" {
            return Err(format!("unknown action {action}"));
        }
        let path = params.iter().find(|(key, _)| key == "path");
        let Some((_, path)) = path.filter(|(_, path)| path.ends_with(".md")) else {
            return Err("example-count wants path=<a note's path in the vault>".into());
        };
        count_note(path)
    }
}

export!(Example);
