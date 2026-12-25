//! A config file another program changed since Scoria read it.
//!
//! Obsidian on the same vault, a sync tool bringing in what another machine
//! wrote, a second Scoria window: each can rewrite a `.obsidian/*.json`
//! while this one holds its own copy in memory. A write made from that copy
//! would take the other program's change back. [`three_way`] is what a
//! write does instead: it works out what *this* change is (the value being
//! written against the value Scoria last held) and applies only that to the
//! file as it is now.

use serde_json::{Map, Value};

use crate::same_config_value as same;

/// The file as it should be written: `theirs` (the file on disk now) with
/// what `mine` changed since `base` applied to it.
///
/// `base` is the value Scoria held when it last read or wrote the file, and
/// `mine` the value it wants written now, both as their type serializes
/// them; so the difference between the two is exactly the change being
/// made. Key by key in a map:
///
/// - a key `mine` left as `base` had it keeps whatever `theirs` says, a
///   removal included: the other program's change stands;
/// - a key `mine` changed or added takes `mine`'s value, unless both sides
///   changed it and it holds a map or a list, which are merged the same way
///   one level down;
/// - a key only `theirs` has stays where it is: one Scoria does not model,
///   or one the other program added;
/// - a key `base` had and `mine` has not is removed, unless `keep_missing`:
///   a merged write ([`crate::Vault::write_config`]) never removes a key,
///   since its types skip the ones they hold no value for.
///
/// The result keeps `theirs`' key order, with keys only `mine` has appended:
/// the order the file has is not Scoria's to change. Lists are merged by
/// [`merge_lists`]. Anything else is `mine` where `mine` changed it and
/// `theirs` where it did not.
pub fn three_way(base: &Value, theirs: Value, mine: &Value, keep_missing: bool) -> Value {
    match (base, theirs, mine) {
        (Value::Object(base), Value::Object(theirs), Value::Object(mine)) => {
            Value::Object(merge_maps(base, theirs, mine, keep_missing))
        }
        (Value::Array(base), Value::Array(theirs), Value::Array(mine)) => {
            Value::Array(merge_lists(base, theirs, mine, keep_missing))
        }
        (base, theirs, mine) => {
            if same(base, mine) {
                theirs
            } else {
                mine.clone()
            }
        }
    }
}

fn merge_maps(
    base: &Map<String, Value>,
    theirs: Map<String, Value>,
    mine: &Map<String, Value>,
    keep_missing: bool,
) -> Map<String, Value> {
    let mut out = theirs;
    for (key, value) in mine {
        let was = base.get(key);
        if was.is_some_and(|was| same(was, value)) {
            continue;
        }
        match (out.get_mut(key), was) {
            // In place: `Map::remove` and `insert` would move the key to
            // the end of the file.
            (Some(slot), Some(was)) => {
                let theirs = std::mem::replace(slot, Value::Null);
                *slot = three_way(was, theirs, value, keep_missing);
            }
            // Both sides added it. Two maps are joined, this change's keys
            // over the other's; otherwise this change is the later one.
            (Some(slot), None) => {
                let theirs = std::mem::replace(slot, Value::Null);
                *slot = three_way(&empty_like(value), theirs, value, true);
            }
            (None, _) => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    if !keep_missing {
        for key in base.keys() {
            if !mine.contains_key(key) {
                out.shift_remove(key);
            }
        }
    }
    out
}

/// The empty value of `value`'s kind: the base two sides that both added a
/// key are merged against.
pub(crate) fn empty_like(value: &Value) -> Value {
    match value {
        Value::Object(_) => Value::Object(Map::new()),
        Value::Array(_) => Value::Array(Vec::new()),
        _ => Value::Null,
    }
}

/// A list both sides may have changed: `theirs`, less the entries `mine`
/// took out of `base`, plus the entries `mine` added, each put after the
/// entry it follows in `mine` (or before the one it precedes, or last).
///
/// A list only one side changed is that side's, so a reordering survives
/// when the other side did nothing. When both changed it, the order is
/// `theirs`'. An entry that holds lists or maps of its own (a bookmark
/// group and its `items`) and differs only inside them is the same entry
/// on every side ([`same_entry`]) and is merged one level down rather than
/// taken out and added again, which would leave two of it.
fn merge_lists(
    base: &[Value],
    theirs: Vec<Value>,
    mine: &[Value],
    keep_missing: bool,
) -> Vec<Value> {
    if base.len() == mine.len() && base.iter().zip(mine).all(|(a, b)| same(a, b)) {
        return theirs;
    }
    if theirs == base {
        return mine.to_vec();
    }
    // Which of `mine`'s entries `base` already had, one for one.
    let mut kept = vec![false; mine.len()];
    let mut gone = Vec::new();
    for entry in base {
        match (0..mine.len()).find(|&i| !kept[i] && same(entry, &mine[i])) {
            Some(i) => kept[i] = true,
            None => gone.push(entry),
        }
    }
    let mut out = theirs;
    for entry in gone {
        let changed = (0..mine.len()).find(|&i| !kept[i] && same_entry(entry, &mine[i]));
        let theirs = out.iter().position(|t| same(entry, t));
        match (changed, theirs) {
            // Changed here, untouched there: this side's entry in its place.
            (Some(i), Some(at)) => {
                out[at] = mine[i].clone();
                kept[i] = true;
            }
            (Some(i), None) => {
                // Changed on both sides: merged where the other side has it.
                if let Some(at) = out.iter().position(|t| same_entry(entry, t)) {
                    let theirs = std::mem::replace(&mut out[at], Value::Null);
                    out[at] = three_way(entry, theirs, &mine[i], keep_missing);
                    kept[i] = true;
                }
                // Removed there: left to be added back below, changed.
            }
            (None, Some(at)) => {
                out.remove(at);
            }
            (None, None) => {}
        }
    }
    for i in 0..mine.len() {
        if kept[i] || out.iter().any(|t| same(t, &mine[i])) {
            continue;
        }
        let place = |entry: &Value| out.iter().position(|t| same(t, entry));
        let at = match mine[..i].iter().rev().find_map(place) {
            Some(before) => before + 1,
            None => mine[i + 1..].iter().find_map(place).unwrap_or(out.len()),
        };
        out.insert(at, mine[i].clone());
    }
    out
}

/// Whether two list entries are one entry whose contents differ: both maps,
/// both holding a list or a map, and equal in everything else.
fn same_entry(a: &Value, b: &Value) -> bool {
    let (Value::Object(a), Value::Object(b)) = (a, b) else {
        return false;
    };
    let nested = |v: &Value| v.is_object() || v.is_array();
    let plain = |m: &Map<String, Value>| m.values().filter(|v| !nested(v)).count();
    a.values().any(nested)
        && b.values().any(nested)
        && plain(a) == plain(b)
        && a.iter()
            .filter(|(_, v)| !nested(v))
            .all(|(k, v)| b.get(k).is_some_and(|other| same(v, other)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(value: &Value) -> String {
        serde_json::to_string(value).unwrap()
    }

    #[test]
    fn a_key_this_change_left_alone_keeps_the_other_programs_value() {
        // Memory held line numbers on; the other program turned them off
        // and added two keys; this change turns readable line length off.
        let base = json!({"showLineNumber": true});
        let theirs = json!({"showLineNumber": false, "vimMode": true, "futureKey": 1});
        let mine = json!({"showLineNumber": true, "readableLineLength": false});
        let merged = three_way(&base, theirs, &mine, true);
        assert_eq!(
            text(&merged),
            r#"{"showLineNumber":false,"vimMode":true,"futureKey":1,"readableLineLength":false}"#
        );
    }

    #[test]
    fn a_key_both_changed_takes_this_change() {
        let base = json!({"tabSize": 4, "other": 1});
        let theirs = json!({"other": 2, "tabSize": 8});
        let mine = json!({"tabSize": 2, "other": 1});
        let merged = three_way(&base, theirs, &mine, true);
        assert_eq!(text(&merged), r#"{"other":2,"tabSize":2}"#);
    }

    #[test]
    fn a_key_the_other_program_removed_stays_removed_unless_this_change_set_it() {
        let base = json!({"a": 1, "b": 2});
        let mine = json!({"a": 1, "b": 3});
        // `a` was removed there and not touched here; `b` was removed there
        // and changed here.
        let merged = three_way(&base, json!({}), &mine, true);
        assert_eq!(text(&merged), r#"{"b":3}"#);
    }

    #[test]
    fn a_removal_is_made_only_by_a_whole_write() {
        // hotkeys.json: this change put a command back on its defaults,
        // the other program bound another one meanwhile.
        let base = json!({"editor:toggle-bold": [], "app:reload": []});
        let theirs = json!({"editor:toggle-bold": [], "app:reload": [], "editor:toggle-code": []});
        let mine = json!({"app:reload": []});
        let whole = three_way(&base, theirs.clone(), &mine, false);
        assert_eq!(text(&whole), r#"{"app:reload":[],"editor:toggle-code":[]}"#);
        let merged = three_way(&base, theirs.clone(), &mine, true);
        assert_eq!(merged, theirs);
    }

    #[test]
    fn nested_maps_merge_key_by_key_and_keep_the_files_order() {
        // types.json: a property typed here, another typed there.
        let base = json!({"types": {"aliases": "aliases", "tags": "tags"}});
        let theirs =
            json!({"types": {"prio": "number", "aliases": "aliases", "tags": "tags"}, "x": 1});
        let mine = json!({"types": {"aliases": "aliases", "tags": "tags", "due": "date"}});
        let merged = three_way(&base, theirs, &mine, false);
        assert_eq!(
            text(&merged),
            r#"{"types":{"prio":"number","aliases":"aliases","tags":"tags","due":"date"},"x":1}"#
        );
    }

    #[test]
    fn a_number_spelled_differently_is_not_a_change() {
        // The type reads `1` and writes `1.0`: that is not this change, so
        // the other program's `2` stands.
        let base = json!({"scale": 1.0, "showTags": false});
        let theirs = json!({"scale": 2, "showTags": false});
        let mine = json!({"scale": 1.0, "showTags": true});
        let merged = three_way(&base, theirs, &mine, true);
        assert_eq!(text(&merged), r#"{"scale":2,"showTags":true}"#);
    }

    #[test]
    fn a_bookmark_added_on_each_side_leaves_both() {
        let alpha = json!({"type": "file", "ctime": 2, "path": "Alpha.md"});
        let beta = json!({"type": "file", "ctime": 1, "path": "Beta.md", "futureField": 1});
        let base = json!({"items": []});
        let theirs = json!({"items": [beta], "futureKey": 1});
        let mine = json!({"items": [alpha]});
        let merged = three_way(&base, theirs, &mine, false);
        assert_eq!(merged, json!({"items": [beta, alpha], "futureKey": 1}));
        assert_eq!(
            merged.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["items", "futureKey"]
        );
    }

    #[test]
    fn a_list_entry_removed_here_and_one_added_there() {
        let base = json!(["a", "b", "c"]);
        let merged = three_way(
            &base,
            json!(["a", "b", "c", "d"]),
            &json!(["a", "c"]),
            false,
        );
        assert_eq!(merged, json!(["a", "c", "d"]));
        // Removed on both sides: once.
        let merged = three_way(&base, json!(["a", "c", "d"]), &json!(["a", "c"]), false);
        assert_eq!(merged, json!(["a", "c", "d"]));
        // Added on both sides: once.
        let merged = three_way(
            &base,
            json!(["a", "b", "c", "d"]),
            &json!(["a", "b", "c", "d"]),
            false,
        );
        assert_eq!(merged, json!(["a", "b", "c", "d"]));
    }

    #[test]
    fn an_added_entry_goes_after_the_one_it_follows() {
        let base = json!(["a", "b"]);
        let merged = three_way(
            &base,
            json!(["x", "a", "b", "y"]),
            &json!(["a", "new", "b"]),
            false,
        );
        assert_eq!(merged, json!(["x", "a", "new", "b", "y"]));
        let merged = three_way(
            &base,
            json!(["x", "a", "b"]),
            &json!(["first", "a", "b"]),
            false,
        );
        assert_eq!(merged, json!(["x", "first", "a", "b"]));
    }

    #[test]
    fn a_reordering_survives_when_the_other_side_did_nothing_to_the_list() {
        let base = json!({"pinned": ["a", "b", "c"], "n": 1});
        let theirs = json!({"pinned": ["a", "b", "c"], "n": 2});
        let mine = json!({"pinned": ["c", "a", "b"], "n": 1});
        let merged = three_way(&base, theirs, &mine, false);
        assert_eq!(merged, json!({"pinned": ["c", "a", "b"], "n": 2}));
    }

    #[test]
    fn a_group_changed_on_both_sides_stays_one_group() {
        let file = |p: &str| json!({"type": "file", "ctime": 1, "path": p});
        let group =
            |items: Vec<Value>| json!({"type": "group", "ctime": 5, "title": "G", "items": items});
        let base = json!({"items": [group(vec![file("A.md")])]});
        let theirs = json!({"items": [group(vec![file("A.md"), file("B.md")])]});
        let mine = json!({"items": [group(vec![file("A.md"), file("C.md")])]});
        let merged = three_way(&base, theirs, &mine, false);
        assert_eq!(
            merged,
            json!({"items": [group(vec![file("A.md"), file("C.md"), file("B.md")])]})
        );
    }

    #[test]
    fn an_entry_changed_here_and_untouched_there_keeps_its_place() {
        let base = json!([{"path": "A.md"}, {"path": "B.md"}]);
        let theirs = json!([{"path": "A.md"}, {"path": "B.md"}, {"path": "C.md"}]);
        let mine = json!([{"path": "A.md", "title": "First"}, {"path": "B.md"}]);
        let merged = three_way(&base, theirs, &mine, false);
        assert_eq!(
            merged,
            json!([{"path": "A.md", "title": "First"}, {"path": "B.md"}, {"path": "C.md"}])
        );
    }

    #[test]
    fn a_file_that_is_no_longer_a_map_is_replaced_by_a_changed_value() {
        let base = json!({"a": 1});
        assert_eq!(
            three_way(&base, json!([1, 2]), &json!({"a": 2}), true),
            json!({"a": 2})
        );
        // Nothing changed here: the file stands as the other program left it.
        assert_eq!(
            three_way(&base, json!([1, 2]), &json!({"a": 1}), true),
            json!([1, 2])
        );
    }
}
