//! The guest of `tests/host.rs`: commands that behave, one for each thing a
//! plugin should not do, and the vault calls each capability gates. With the
//! `events` feature (the default) it is a guest of the `plugin-events` world
//! and handles events too; without it, of `plugin` alone (`guest-plain.wasm`).

#[cfg(feature = "events")]
wit_bindgen::generate!({
    world: "plugin-events",
    path: "../../wit",
});
#[cfg(not(feature = "events"))]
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
                    _ => {}
                }
            }
            // `{"events":N}`, where the manifest grants `pluginData`.
            if let Ok(json) = data::load() {
                let digits: String = json
                    .unwrap_or_default()
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect();
                let seen = digits.parse::<usize>().unwrap_or(0) + batch.len();
                data::save(&format!("{{\"events\":{seen}}}"))?;
            }
            Ok(())
        }
    }
}

export!(TestGuest);
