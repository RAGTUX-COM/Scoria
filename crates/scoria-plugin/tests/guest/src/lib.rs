//! The guest of `tests/host.rs`: commands that behave, one for each thing a
//! plugin should not do, and the vault calls each capability gates. Two
//! features, both on by default, add the two optional exports: `events` the
//! event handler of the `plugin-events` world, `settings` the settings tab of
//! `plugin-settings`. With both the guest is one of `plugin-events-settings`
//! (`guest-events-settings` in name only: no such build is kept), with one
//! of that one's world (`guest-events.wasm`, `guest-settings.wasm`), and
//! with neither of `plugin` alone (`guest-plain.wasm`). The third, `menus`,
//! on by default and needing the other two, adds menu rows and suggest
//! modals (`guest.wasm`): the guest then names a world written here, as a
//! plugin outside the package would, since the package has no world with
//! all four. The fourth, `workspace`, built with `events` alone
//! (`guest-workspace.wasm`), adds the workspace events' handler beside the
//! vault's, again in a world of the guest's own.

#[cfg(feature = "menus")]
wit_bindgen::generate!({
    inline: "
        package scoria:test-guest;
        world guest {
            include scoria:plugin/plugin@0.1.0;
            export scoria:plugin/events@0.1.0;
            export scoria:plugin/settings@0.1.0;
            export scoria:plugin/menus@0.1.0;
            import scoria:plugin/suggest@0.1.0;
            export scoria:plugin/suggest-handler@0.1.0;
        }
    ",
    path: "../../wit",
    world: "scoria:test-guest/guest",
    // The interfaces are another package's, which the macro binds only
    // when told to.
    generate_all,
});
#[cfg(all(feature = "events", feature = "settings", not(feature = "menus")))]
wit_bindgen::generate!({
    world: "plugin-events-settings",
    path: "../../wit",
});
#[cfg(all(
    feature = "events",
    not(feature = "settings"),
    not(feature = "workspace")
))]
wit_bindgen::generate!({
    world: "plugin-events",
    path: "../../wit",
});
#[cfg(all(feature = "workspace", not(feature = "settings")))]
wit_bindgen::generate!({
    inline: "
        package scoria:test-guest;
        world guest {
            include scoria:plugin/plugin@0.1.0;
            export scoria:plugin/events@0.1.0;
            export scoria:plugin/workspace-events@0.1.0;
        }
    ",
    path: "../../wit",
    world: "scoria:test-guest/guest",
    generate_all,
});
#[cfg(all(feature = "settings", not(feature = "events")))]
wit_bindgen::generate!({
    world: "plugin-settings",
    path: "../../wit",
});
#[cfg(not(any(feature = "events", feature = "settings")))]
wit_bindgen::generate!({
    world: "plugin",
    path: "../../wit",
});

use scoria::plugin::{data, metadata, vault, workspace};

struct TestGuest;

fn command(id: &str, name: &str, has_check: bool) -> Command {
    Command {
        id: id.into(),
        name: name.into(),
        has_check,
    }
}

/// Adds a line to the end of a note, through `vault.read` and `vault.modify`.
fn append(path: &str) -> Result<(), String> {
    let mut text = vault::read(path)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str("Appended by the test guest.\n");
    vault::modify(path, &text)
}

#[allow(clippy::empty_loop)]
fn spin() -> ! {
    loop {}
}

impl Guest for TestGuest {
    fn commands() -> Vec<Command> {
        vec![
            command("count-words", "Count words", true),
            command("append-line", "Append a line", false),
            command("read-other", "Read another note", false),
            command("spin", "Never return", false),
            command("crash", "Trap", false),
            command("slow-check", "Never answer its check", true),
            command("append-other", "Append a line to Other.md", false),
            command("same-other", "Write Other.md back unchanged", false),
            command("append-then-fail", "Append to Other.md, then fail", false),
            command("inspect", "Inspect Other.md", false),
            command("count-runs", "Count its runs in data.json", false),
            command("save-loaded", "Save data.json as loaded", false),
            command("save-garbage", "Save what is not JSON", false),
            command("pick-note", "Pick a note", false),
            command("suggest-twice", "Open two suggest modals", false),
            command(
                "suggest-bad",
                "Open a suggest modal listing an item twice",
                false,
            ),
        ]
    }

    fn check(id: String, active_path: Option<String>) -> bool {
        match id.as_str() {
            "count-words" => active_path.is_some_and(|path| path.ends_with(".md")),
            "slow-check" => spin(),
            _ => false,
        }
    }

    fn run(id: String, active_path: Option<String>) -> Result<(), String> {
        match id.as_str() {
            "count-words" => {
                let path = active_path.ok_or("no active note")?;
                let words = vault::read(&path)?.split_whitespace().count();
                workspace::notice(&format!("{path}: {words} words"));
                Ok(())
            }
            "append-line" => {
                let path = active_path.ok_or("no active note")?;
                let mut text = vault::read(&path)?;
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str("Appended by the test guest.\n");
                vault::modify(&path, &text)?;
                workspace::notice("Appended");
                Ok(())
            }
            "read-other" => {
                let text = vault::read("Other.md")?;
                workspace::notice(&format!("Other.md: {} bytes", text.len()));
                Ok(())
            }
            "append-other" => {
                append("Other.md")?;
                // What it wrote is what it reads back, before it is on disk.
                let text = vault::read("Other.md")?;
                workspace::notice(&format!("Other.md: {} bytes", text.len()));
                Ok(())
            }
            "same-other" => vault::modify("Other.md", &vault::read("Other.md")?),
            // What the vault and the metadata cache say about Other.md.
            "inspect" => {
                let files: Vec<String> = vault::files()?.into_iter().map(|f| f.path).collect();
                workspace::notice(&format!("files: {}", files.join(", ")));
                let meta = metadata::file("Other.md")?.ok_or("Other.md has no metadata")?;
                let links: Vec<String> = meta.links.iter().map(|l| l.link.clone()).collect();
                let headings: Vec<String> = meta
                    .headings
                    .iter()
                    .map(|h| format!("{} {}@{}", h.level, h.heading, h.position.start.line))
                    .collect();
                let sections: Vec<String> = meta.sections.iter().map(|s| s.type_.clone()).collect();
                workspace::notice(&format!(
                    "links: {}; headings: {}; sections: {}; tags: {}; frontmatter: {}",
                    links.join(", "),
                    headings.join(", "),
                    sections.join(", "),
                    meta.tags.len(),
                    meta.frontmatter.unwrap_or_default()
                ));
                let none = metadata::file("Missing.md")?;
                workspace::notice(&format!("Missing.md: {}", none.is_some()));
                let target = metadata::resolve("other#Heading|alias", "Note.md")?;
                workspace::notice(&format!("resolves: {target:?}"));
                Ok(())
            }
            // `{"runs":N}`, one more each time, kept the way the plugin
            // writes it.
            "count-runs" => {
                let runs = data::load()?
                    .and_then(|json| {
                        let digits: String = json.chars().filter(char::is_ascii_digit).collect();
                        digits.parse::<u64>().ok()
                    })
                    .unwrap_or(0);
                data::save(&format!("{{\n  \"runs\": {}\n}}", runs + 1))?;
                // A second load sees what this run saved.
                let again = data::load()?.unwrap_or_default();
                workspace::notice(&format!("runs: {}; now {again}", runs + 1));
                Ok(())
            }
            "save-loaded" => data::save(&data::load()?.unwrap_or_else(|| "{}".into())),
            "save-garbage" => data::save("{not json"),
            "append-then-fail" => {
                append("Other.md")?;
                Err("failed after the change".into())
            }
            "spin" => spin(),
            "crash" => unreachable!("the test guest's trap"),
            #[cfg(feature = "menus")]
            "pick-note" => suggest::open(&suggest::notes()),
            #[cfg(feature = "menus")]
            "suggest-twice" => {
                suggest::open(&suggest::notes())?;
                suggest::open(&suggest::notes())
            }
            #[cfg(feature = "menus")]
            "suggest-bad" => {
                let mut modal = suggest::notes();
                modal.items.push(modal.items[0].clone());
                suggest::open(&modal)
            }
            other => Err(format!("unknown command {other}")),
        }
    }

    fn code_blocks() -> Vec<String> {
        ["test-list", "test-fail", "test-spin", "test-vault"]
            .map(String::from)
            .to_vec()
    }

    fn process(language: String, source: String, source_path: String) -> Result<String, String> {
        match language.as_str() {
            // Each line an item of a list, and where the block was.
            "test-list" => {
                let mut out: String = source.lines().map(|l| format!("- {l}\n")).collect();
                out.push_str(&format!("\nIn *{source_path}*\n"));
                Ok(out)
            }
            "test-fail" => Err(format!("cannot draw {source:?}")),
            "test-spin" => spin(),
            // A processor is answered no vault call, granted or not.
            "test-vault" => Ok(match vault::read(&source) {
                Ok(_) => "read".to_string(),
                Err(error) => format!("refused: {error}"),
            }),
            other => Err(format!("unknown language {other}")),
        }
    }
}

/// The settings tab: one row of each kind, a row that is there only while a
/// toggle is on, and buttons that fail, trap and never return.
#[cfg(feature = "settings")]
mod settings {
    use super::exports::scoria::plugin::settings::{
        ButtonComponent, Control, DropdownComponent, DropdownOption, Guest as SettingsGuest,
        Setting, SliderComponent, TextComponent, Value,
    };
    use super::scoria::plugin::{data, vault, workspace};
    use super::{append, spin, TestGuest};

    /// Where the settings live when the manifest grants no `pluginData`: the
    /// instance's memory, gone when the plugin is started again.
    static MEMORY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

    fn stored() -> String {
        match data::load() {
            Ok(json) => json.unwrap_or_default(),
            Err(_) => MEMORY.lock().unwrap().clone().unwrap_or_default(),
        }
    }

    fn store(json: String) -> Result<(), String> {
        if data::load().is_ok() {
            data::save(&json)
        } else {
            *MEMORY.lock().unwrap() = Some(json);
            Ok(())
        }
    }

    /// The token after `"key":` in the flat object this guest writes: a string
    /// with its quotes, or a bare word.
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
                '\n' => out.push_str("\\n"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn unquoted(token: &str) -> String {
        let body = &token[1..token.len() - 1];
        let mut out = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some(c) => out.push(c),
                    None => {}
                },
                c => out.push(c),
            }
        }
        out
    }

    struct Options {
        loud: bool,
        label: String,
        notes: String,
        mode: String,
        /// The slider's value in tenths. A float is neither parsed nor written
        /// here: that code alone would double the component.
        size: i64,
        /// The event handler's count, which shares the file: kept as found.
        events: Option<String>,
    }

    /// `7.5` as 75, `7` as 70.
    fn tenths(token: &str) -> Option<i64> {
        let (whole, tenth) = token.split_once('.').unwrap_or((token, "0"));
        Some(whole.parse::<i64>().ok()? * 10 + tenth.get(..1)?.parse::<i64>().ok()?)
    }

    /// 75 as `7.5`, 70 as `7`.
    fn decimal(tenths: i64) -> String {
        match tenths % 10 {
            0 => format!("{}", tenths / 10),
            tenth => format!("{}.{tenth}", tenths / 10),
        }
    }

    impl Options {
        fn read(json: &str) -> Options {
            let text = |key: &str, default: &str| {
                raw(json, key)
                    .filter(|token| token.len() >= 2 && token.starts_with('"'))
                    .map(unquoted)
                    .unwrap_or_else(|| default.to_string())
            };
            Options {
                loud: raw(json, "loud") == Some("true"),
                label: text("label", ""),
                notes: text("notes", ""),
                mode: text("mode", "words"),
                size: raw(json, "size").and_then(tenths).unwrap_or(30),
                events: raw(json, "events").map(str::to_string),
            }
        }
        fn json(&self) -> String {
            let events = match &self.events {
                Some(count) => format!("\"events\":{count}, "),
                None => String::new(),
            };
            format!(
                "{{{events}\"loud\": {}, \"label\": {}, \"notes\": {}, \"mode\": {}, \"size\": {}}}",
                self.loud,
                quoted(&self.label),
                quoted(&self.notes),
                quoted(&self.mode),
                decimal(self.size)
            )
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

    fn press(id: &str, name: &str, warning: bool) -> Setting {
        let button = ButtonComponent {
            text: name.into(),
            cta: false,
            warning,
        };
        row(id, name, "", Control::Button(button))
    }

    impl SettingsGuest for TestGuest {
        fn display() -> Vec<Setting> {
            let json = stored();
            if json.contains("\"tab\": \"none\"") {
                return Vec::new();
            }
            if json.contains("\"tab\": \"spin\"") {
                spin();
            }
            let options = Options::read(&json);
            let field = |value: &str, placeholder: &str| TextComponent {
                value: value.into(),
                placeholder: placeholder.into(),
            };
            let mut rows = vec![
                Setting {
                    heading: true,
                    ..row("", "Test settings", "", Control::None)
                },
                row(
                    "loud",
                    "Loud",
                    "Shout the count.",
                    Control::Toggle(options.loud),
                ),
            ];
            // A row that is there only while another is on.
            if options.loud {
                let label = field(&options.label, "Label");
                rows.push(row("label", "Label", "", Control::Text(label)));
            }
            let modes = [("words", "Words"), ("chars", "Characters")];
            rows.extend([
                row(
                    "notes",
                    "Notes",
                    "",
                    Control::TextArea(field(&options.notes, "Notes")),
                ),
                row(
                    "mode",
                    "Count",
                    "",
                    Control::Dropdown(DropdownComponent {
                        options: modes
                            .iter()
                            .map(|(value, display)| DropdownOption {
                                value: value.to_string(),
                                display: display.to_string(),
                            })
                            .collect(),
                        value: options.mode.clone(),
                    }),
                ),
                row(
                    "size",
                    "Size",
                    "",
                    Control::Slider(SliderComponent {
                        min: 0.0,
                        max: 10.0,
                        step: 0.5,
                        value: options.size as f64 / 10.0,
                    }),
                ),
                Setting {
                    disabled: true,
                    ..row("locked", "Locked", "", Control::Toggle(false))
                },
                press("reset", "Reset", true),
                press("fail", "Save, then fail", false),
                press("touch", "Append a line to Other.md", false),
                press("spin", "Never return", false),
                press("crash", "Trap", false),
            ]);
            // What a tab is answered when it tries to change something.
            let save = data::save("{}").err().unwrap_or_else(|| "saved".into());
            let modify = vault::modify("Other.md", "changed\n")
                .err()
                .unwrap_or_else(|| "modified".into());
            rows.push(row(
                "",
                "While displayed",
                &format!("save: {save}; modify: {modify}"),
                Control::None,
            ));
            rows
        }

        fn change(id: String, value: Value) -> Result<(), String> {
            let mut options = Options::read(&stored());
            match (id.as_str(), value) {
                ("loud", Value::Toggle(on)) => options.loud = on,
                ("label", Value::Text(text)) => options.label = text,
                ("notes", Value::Text(text)) => options.notes = text,
                ("mode", Value::Dropdown(mode)) => options.mode = mode,
                ("size", Value::Slider(size)) => options.size = (size * 10.0) as i64,
                ("reset", Value::Click) => {
                    workspace::notice("Settings reset");
                    return store("{}".into());
                }
                ("fail", Value::Click) => {
                    options.loud = !options.loud;
                    store(options.json())?;
                    return Err("failed after the save".into());
                }
                ("touch", Value::Click) => return append("Other.md"),
                ("spin", Value::Click) => spin(),
                ("crash", Value::Click) => unreachable!("the test guest's trap"),
                (other, _) => return Err(format!("unknown setting {other}")),
            }
            store(options.json())
        }
    }
}

/// What a test asks of the handler it asks by the file an event names:
/// `Spin.md` never returns, `Crash.md` traps, `Fail.md` is an error, a
/// `modify` of `Loop.md` appends a line to it, a `changed` of `Meta.md`
/// reads its record, and a `resolved` appends a line to `Stamp.md` if the
/// vault has one. Every batch is told in one notice and, where the plugin
/// may keep data, counted in `data.json`.
#[cfg(feature = "events")]
mod events {
    use super::exports::scoria::plugin::events::{Event, Guest};
    use super::scoria::plugin::{data, metadata, vault, workspace};
    use super::{append, spin, TestGuest};

    fn told(event: &Event) -> String {
        match event {
            Event::Create(p) => format!("create {p}"),
            Event::Modify(p) => format!("modify {p}"),
            Event::Delete(p) => format!("delete {p}"),
            Event::Rename(r) => format!("rename {} -> {}", r.old_path, r.path),
            Event::Changed(p) => format!("changed {p}"),
            Event::Deleted(p) => format!("deleted {p}"),
            Event::Resolve(p) => format!("resolve {p}"),
            Event::Resolved => "resolved".to_string(),
            Event::Rescan => "rescan".to_string(),
        }
    }

    const KEY: &str = "\"events\":";

    /// The count `data.json` holds, and the bytes its digits are at.
    fn count(json: &str) -> Option<(usize, std::ops::Range<usize>)> {
        let start = json.find(KEY)? + KEY.len();
        let digits = json[start..].bytes().take_while(u8::is_ascii_digit).count();
        let n = json[start..start + digits].parse().ok()?;
        Some((n, start..start + digits))
    }

    fn seen(json: &str) -> usize {
        count(json).map_or(0, |(n, _)| n)
    }

    /// `json` with the count set to `seen`, everything else as it was.
    fn counted(json: &str, seen: usize) -> String {
        if let Some((_, at)) = count(json) {
            return format!("{}{seen}{}", &json[..at.start], &json[at.end..]);
        }
        match json.trim().strip_prefix('{').map(str::trim_start) {
            Some(rest) if rest != "}" => format!("{{{KEY}{seen}, {rest}"),
            _ => format!("{{{KEY}{seen}}}"),
        }
    }

    impl Guest for TestGuest {
        fn handle(batch: Vec<Event>) -> Result<(), String> {
            if batch.len() <= 8 {
                let all: Vec<String> = batch.iter().map(told).collect();
                workspace::notice(&format!("events: {}", all.join(", ")));
            } else {
                workspace::notice(&format!(
                    "events: {} from {} to {}",
                    batch.len(),
                    told(&batch[0]),
                    told(&batch[batch.len() - 1])
                ));
            }
            for event in &batch {
                match event {
                    Event::Modify(p) if p == "Spin.md" => spin(),
                    Event::Modify(p) if p == "Crash.md" => unreachable!("the handler's trap"),
                    Event::Modify(p) if p == "Fail.md" => {
                        append("Other.md")?;
                        return Err("the handler failed".into());
                    }
                    Event::Modify(p) if p == "Loop.md" => append(p)?,
                    Event::Changed(p) if p == "Meta.md" => {
                        let meta = metadata::file(p)?.ok_or("Meta.md has no metadata")?;
                        workspace::notice(&format!("Meta.md: {} headings", meta.headings.len()));
                    }
                    Event::Resolved if vault::read("Stamp.md").is_ok() => append("Stamp.md")?,
                    // A handler opens no modal: nobody asked for one.
                    #[cfg(feature = "menus")]
                    Event::Modify(p) if p == "Suggest.md" => {
                        let error = super::suggest::open(&super::suggest::notes()).unwrap_err();
                        workspace::notice(&format!("suggest: {error}"));
                    }
                    _ => {}
                }
            }
            // `"events":N` in `data.json`, where the manifest grants
            // `pluginData`: alone there, or first among the settings the
            // tab keeps in the same object.
            if let Ok(json) = data::load() {
                let json = json.unwrap_or_default();
                let seen = seen(&json) + batch.len();
                data::save(&counted(&json, seen))?;
            }
            Ok(())
        }
    }
}

/// The workspace events' handler: every batch is told in one notice, a
/// `file-open` of `Spin.md` never returns, one of `Crash.md` traps, one of
/// `Fail.md` is answered with an error and one of `Loop.md` appends a line
/// to that note.
#[cfg(feature = "workspace")]
mod workspace_events {
    use super::exports::scoria::plugin::workspace_events::{Guest, WorkspaceEvent};
    use super::scoria::plugin::workspace;
    use super::{append, spin, TestGuest};

    fn told(event: &WorkspaceEvent) -> String {
        match event {
            WorkspaceEvent::FileOpen(file) => {
                format!("file-open {}", file.as_deref().unwrap_or("null"))
            }
            WorkspaceEvent::ActiveLeafChange(None) => "active-leaf-change null".to_string(),
            WorkspaceEvent::ActiveLeafChange(Some(leaf)) => match &leaf.file {
                Some(file) => format!("active-leaf-change {} {file}", leaf.view_type),
                None => format!("active-leaf-change {}", leaf.view_type),
            },
            WorkspaceEvent::Rescan => "rescan".to_string(),
        }
    }

    impl Guest for TestGuest {
        fn handle(batch: Vec<WorkspaceEvent>) -> Result<(), String> {
            let all: Vec<String> = batch.iter().map(told).collect();
            workspace::notice(&format!("workspace: {}", all.join(", ")));
            for event in &batch {
                match event {
                    WorkspaceEvent::FileOpen(Some(p)) if p == "Spin.md" => spin(),
                    WorkspaceEvent::FileOpen(Some(p)) if p == "Crash.md" => {
                        unreachable!("the workspace handler's trap")
                    }
                    WorkspaceEvent::FileOpen(Some(p)) if p == "Fail.md" => {
                        return Err("the workspace handler failed".into());
                    }
                    WorkspaceEvent::FileOpen(Some(p)) if p == "Loop.md" => append(p)?,
                    _ => {}
                }
            }
            Ok(())
        }
    }
}

/// Suggest modals: the one the commands and menu rows open, and what the
/// guest does with a choice from it.
#[cfg(feature = "menus")]
mod suggest {
    use super::exports::scoria::plugin::suggest_handler::Guest;
    use super::scoria::plugin::suggest::{self, SuggestModal, Suggestion};
    use super::scoria::plugin::workspace;
    use super::{append, TestGuest};

    fn modal(id: &str, items: &[&str]) -> SuggestModal {
        SuggestModal {
            id: id.into(),
            placeholder: "Pick a note".into(),
            empty_state_text: "No notes".into(),
            items: items
                .iter()
                .map(|path| Suggestion {
                    id: path.to_string(),
                    text: path.trim_end_matches(".md").to_string(),
                })
                .collect(),
        }
    }

    /// `notes`: what a test chooses from. `Other.md` appends a line to it,
    /// `Chain.md` opens a second modal, `Crash.md` traps.
    pub fn notes() -> SuggestModal {
        modal("notes", &["Note.md", "Other.md", "Chain.md", "Crash.md"])
    }

    pub fn open(modal: &SuggestModal) -> Result<(), String> {
        suggest::open(modal)
    }

    impl Guest for TestGuest {
        fn choose(modal: String, item: String) -> Result<(), String> {
            workspace::notice(&format!("chose {item} from {modal}"));
            match (modal.as_str(), item.as_str()) {
                ("notes", "Other.md") => append("Other.md"),
                ("notes", "Chain.md") => open(&self::modal("again", &["Last.md"])),
                ("notes", "Crash.md") => unreachable!("the choice's trap"),
                _ => Ok(()),
            }
        }
    }
}

/// Menu rows. A file's menu has a row that appends a line to the file, a
/// disabled one, one that opens the suggest modal and one that traps; a
/// folder's has one row; the editor's has a row that upper-cases the
/// selection, or tells the caret. The file asked about decides the rest:
/// `Spin.md` never answers, `Crash.md` traps, `Bad.md` answers a row the
/// host refuses, and `Write.md` tells what changing things answered.
#[cfg(feature = "menus")]
mod menus {
    use super::exports::scoria::plugin::menus::{EditorTarget, Guest, MenuItem, Target};
    use super::scoria::plugin::{data, vault, workspace};
    use super::{append, spin, TestGuest};

    fn row(id: &str, title: &str, icon: &str, section: &str) -> MenuItem {
        MenuItem {
            id: id.into(),
            title: title.into(),
            icon: icon.into(),
            section: section.into(),
            disabled: false,
            checked: false,
        }
    }

    impl Guest for TestGuest {
        fn items(target: Target) -> Vec<MenuItem> {
            match target {
                Target::File(file) if file.folder => {
                    vec![row("folder", "In this folder", "folder", "")]
                }
                Target::File(file) => match file.path.as_str() {
                    "Spin.md" => spin(),
                    "Crash.md" => unreachable!("the menu's trap"),
                    "Bad.md" => vec![row("a b", "Bad", "", "")],
                    "Write.md" => {
                        let modify = vault::modify("Write.md", "x").unwrap_err();
                        let save = data::save("{}").unwrap_err();
                        let suggest = super::suggest::open(&super::suggest::notes()).unwrap_err();
                        workspace::notice("not shown");
                        vec![
                            row("modify", &format!("modify: {modify}"), "", ""),
                            row("save", &format!("save: {save}"), "", ""),
                            row("suggest", &format!("suggest: {suggest}"), "", ""),
                        ]
                    }
                    path => {
                        let read = match vault::read(path) {
                            Ok(text) => format!("{} bytes", text.len()),
                            Err(error) => error,
                        };
                        vec![
                            row(
                                "stamp",
                                &format!("Stamp {path} ({read})"),
                                "stamp",
                                "action",
                            ),
                            MenuItem {
                                disabled: true,
                                checked: true,
                                ..row("off", "Disabled", "", "action")
                            },
                            row("pick", "Pick a note", "list", ""),
                            row("crash", "Trap", "", "danger"),
                            row("fail", "Fail", "", "danger"),
                        ]
                    }
                },
                Target::Editor(EditorTarget {
                    selection, from, ..
                }) => match selection.is_empty() {
                    true => vec![row("caret", &format!("At {from}"), "", "")],
                    false => vec![row(
                        "upper",
                        &format!("Upper-case {selection}"),
                        "case-sensitive",
                        "selection",
                    )],
                },
            }
        }

        fn click(target: Target, id: String) -> Result<(), String> {
            match (target, id.as_str()) {
                (Target::File(file), "stamp") => {
                    append(&file.path)?;
                    workspace::notice(&format!("stamped {}", file.path));
                    Ok(())
                }
                (Target::File(file), "folder") => {
                    workspace::notice(&format!("folder {}", file.path));
                    Ok(())
                }
                (_, "pick") => super::suggest::open(&super::suggest::notes()),
                (_, "crash") => unreachable!("the click's trap"),
                (_, "fail") => Err("the row failed".into()),
                (Target::Editor(editor), "upper") => {
                    let text = vault::read(&editor.path)?;
                    let (from, to) = (editor.from as usize, editor.to as usize);
                    let middle = text.get(from..to).ok_or("no such selection")?;
                    let new = format!("{}{}{}", &text[..from], middle.to_uppercase(), &text[to..]);
                    vault::modify(&editor.path, &new)
                }
                (_, other) => Err(format!("unknown row {other}")),
            }
        }
    }
}

export!(TestGuest);

/// The links' handler, `guest-protocol.wasm`: the feature `protocol` built
/// alone, so the guest is of `plugin` and this besides. Its bindings are a
/// second world's, made here and exporting the one interface, which
/// `wasm-tools component new` joins to the world above: nothing before this
/// line had to change for it, and the other guests are built as they were.
#[cfg(feature = "protocol")]
mod protocol {
    wit_bindgen::generate!({
        inline: "
            package scoria:test-guest-links;
            world links {
                import scoria:plugin/vault@0.1.0;
                import scoria:plugin/workspace@0.1.0;
                export scoria:plugin/protocol-handler@0.1.0;
            }
        ",
        path: "../../wit",
        world: "scoria:test-guest-links/links",
        generate_all,
    });
    use exports::scoria::plugin::protocol_handler::Guest;
    use scoria::plugin::workspace;

    struct Links;

    impl Guest for Links {
        /// Says what it was given; the parameter `do` picks one of the
        /// things a handler should not do, or a change to the vault.
        fn handle(action: String, params: Vec<(String, String)>) -> Result<(), String> {
            let get = |name: &str| {
                let found = params.iter().find(|(key, _)| key == name);
                found.map(|(_, value)| value.as_str())
            };
            match get("do") {
                Some("spin") => super::spin(),
                Some("crash") => unreachable!("the link's trap"),
                Some("fail") => return Err("the link failed".into()),
                Some("append") => super::append(get("path").ok_or("no path")?)?,
                Some("append-then-fail") => {
                    super::append(get("path").ok_or("no path")?)?;
                    return Err("failed after the change".into());
                }
                _ => {}
            }
            let said: Vec<String> = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
            workspace::notice(&format!("link: {action} [{}]", said.join(", ")));
            Ok(())
        }
    }

    export!(Links);
}

/// A links' handler that changes a file and then does not answer `ok`,
/// `guest-protocol-late.wasm`: the feature `protocol-late` built alone, as
/// `protocol` is. The parameter `path` names the file it appends to, and
/// `then` what follows the change: `spin` never returns, `crash` traps,
/// `fail` answers an error, anything else answers `ok`.
#[cfg(feature = "protocol-late")]
mod protocol_late {
    wit_bindgen::generate!({
        inline: "
            package scoria:test-guest-late-links;
            world links {
                import scoria:plugin/vault@0.1.0;
                import scoria:plugin/workspace@0.1.0;
                export scoria:plugin/protocol-handler@0.1.0;
            }
        ",
        path: "../../wit",
        world: "scoria:test-guest-late-links/links",
        generate_all,
    });
    use exports::scoria::plugin::protocol_handler::Guest;

    struct Links;

    impl Guest for Links {
        fn handle(_action: String, params: Vec<(String, String)>) -> Result<(), String> {
            let get = |name: &str| {
                let found = params.iter().find(|(key, _)| key == name);
                found.map(|(_, value)| value.as_str())
            };
            super::append(get("path").ok_or("no path")?)?;
            match get("then") {
                Some("spin") => super::spin(),
                Some("crash") => unreachable!("the link's trap after its change"),
                Some("fail") => Err("failed after the change".into()),
                _ => Ok(()),
            }
        }
    }

    export!(Links);
}
