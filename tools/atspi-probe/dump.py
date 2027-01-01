#!/usr/bin/env python3
"""Dump the AT-SPI tree of the session this runs in, as an outline or as JSON.

AT-SPI is what Orca reads on Linux, so this is the tree a screen reader is
served, after gpui, AccessKit and its AT-SPI adapter have each had their say.
Run it inside the private session `session.sh` starts, never on the desktop:

    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --json out.json
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --click "Open command palette"
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --focused
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --select "Search..." 0 3
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --listen 10
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --set-value "Font size" 20
    tools/atspi-probe/session.sh run tools/atspi-probe/dump.py --within dialog --click "Backlinks"

`--click NAME` runs the first action (AccessKit names it `click`) of the
first object called NAME and reports what it returned (`--role ROLE` with
it takes the first of that role, a note's tab rather than its row in
Files); `--focused` prints the
one object whose state says it has the focus, under the path to it;
`--select NAME START END` moves a field's selection, or its caret when the
two are equal, through the Text interface, as a screen reader's review
commands do; `--listen SECONDS` prints the announcements made in that time
(`object:announcement`, what a live region sends when it comes up or its
text changes: the source, the text and whether it is polite or assertive),
one line each as they arrive; `--set-value NAME NUMBER` sets a slider through
the Value interface, as a screen reader's slider commands do; `--within
ROLE` with `--click` or `--set-value` looks only under the first object of
that role (`dialog`: a section of Settings rather than the sidebar tab of
the same name behind it; `frame=Settings` for the first of that role and
that name, Settings in a window of its own); `--app` keeps only
the applications whose name contains the string. An object with the Value
interface is shown with its value and its range (`value=16 in 10..30 step
1`). An object with the Text
interface is shown with its text, its caret and its selections, and every
object with its attributes (`level`, `posinset`, `setsize`,
`placeholder-text`) and its relations (`controller-for=(list box)`, each
target by its role and name). Needs `Atspi` through
gobject-introspection, which `session.sh run` puts on the path.
"""
import argparse
import json
import sys
import warnings

import gi

gi.require_version("Atspi", "2.0")
# `get_action_name` is deprecated for a `get_name` the Accessible half of the
# same object shadows.
warnings.simplefilter("ignore", DeprecationWarning)
from gi.repository import Atspi, GLib  # noqa: E402


def describe(node):
    """One object as a dict: what a screen reader can ask of it."""
    out = {"role": node.get_role_name()}
    name = node.get_name()
    if name:
        out["name"] = name
    description = node.get_description()
    if description:
        out["description"] = description
    try:
        accessible_id = node.get_accessible_id()
        if accessible_id:
            out["id"] = accessible_id
    except Exception:  # an adapter that does not answer AccessibleId
        pass
    out["states"] = sorted(
        s.value_nick for s in node.get_state_set().get_states()
    )
    attributes = node.get_attributes() or {}
    if attributes:
        out["attributes"] = dict(attributes)
    action = node.get_action_iface()
    if action is not None:
        out["actions"] = [
            action.get_action_name(i) for i in range(action.get_n_actions())
        ]
    text = node.get_text_iface()
    if text is not None:
        # Called on the interface's class: the object is an Accessible too,
        # whose `get_text` is another method.
        count = Atspi.Text.get_character_count(text)
        out["text"] = {
            "text": Atspi.Text.get_text(text, 0, count),
            "caret": Atspi.Text.get_caret_offset(text),
            "selections": [
                [r.start_offset, r.end_offset]
                for r in (
                    Atspi.Text.get_selection(text, i)
                    for i in range(Atspi.Text.get_n_selections(text))
                )
            ],
        }
    relations = {}
    for relation in node.get_relation_set() or []:
        targets = [relation.get_target(i) for i in range(relation.get_n_targets())]
        relations[relation.get_relation_type().value_nick] = [
            (t.get_role_name() + (" " + json.dumps(t.get_name()) if t.get_name() else ""))
            for t in targets
            if t is not None
        ]
    if relations:
        out["relations"] = relations
    value = node.get_value_iface()
    if value is not None:
        out["value"] = {
            "current": Atspi.Value.get_current_value(value),
            "minimum": Atspi.Value.get_minimum_value(value),
            "maximum": Atspi.Value.get_maximum_value(value),
            "increment": Atspi.Value.get_minimum_increment(value),
        }
    component = node.get_component_iface()
    if component is not None:
        e = component.get_extents(Atspi.CoordType.WINDOW)
        out["extents"] = [e.x, e.y, e.width, e.height]
    out["interfaces"] = sorted(node.get_interfaces())
    return out


def walk(node, depth=0, limit=40):
    out = describe(node)
    if depth < limit:
        children = []
        for i in range(node.get_child_count()):
            child = node.get_child_at_index(i)
            if child is not None:
                children.append(walk(child, depth + 1, limit))
        if children:
            out["children"] = children
    return out


def outline(tree, depth=0, lines=None):
    lines = [] if lines is None else lines
    states = [
        s
        for s in tree["states"]
        if s not in ("enabled", "sensitive", "showing", "visible")
    ]
    parts = [tree["role"]]
    if "name" in tree:
        parts.append(json.dumps(tree["name"]))
    if "description" in tree:
        parts.append("description=" + json.dumps(tree["description"]))
    if "id" in tree:
        parts.append("id=" + tree["id"])
    if states:
        parts.append("[" + " ".join(states) + "]")
    for key, value in sorted(tree.get("attributes", {}).items()):
        if key != "toolkit":
            parts.append(f"{key}={value}")
    for key, targets in sorted(tree.get("relations", {}).items()):
        parts.append(f"{key}=" + ",".join(f"({t})" for t in targets))
    if "text" in tree:
        text = tree["text"]
        parts.append("text=" + json.dumps(text["text"]) + f" caret={text['caret']}")
        for start, end in text["selections"]:
            parts.append(f"selection={start}..{end}")
    if "value" in tree:
        v = tree["value"]
        parts.append(
            f"value={v['current']:g} in {v['minimum']:g}..{v['maximum']:g} step {v['increment']:g}"
        )
    if tree.get("actions"):
        parts.append("actions=" + ",".join(tree["actions"]))
    lines.append("  " * depth + " ".join(parts))
    for child in tree.get("children", []):
        outline(child, depth + 1, lines)
    return lines


def find(node, name, role=None):
    if node.get_name() == name and role in (None, node.get_role_name()):
        return node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            hit = find(child, name, role)
            if hit is not None:
                return hit
    return None


def find_role(node, role, name=None):
    if node.get_role_name() == role and name in (None, node.get_name()):
        return node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            hit = find_role(child, role, name)
            if hit is not None:
                return hit
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--app", default="", help="only applications whose name contains this")
    ap.add_argument("--json", metavar="FILE", help="write the tree as JSON")
    ap.add_argument("--click", metavar="NAME", help="run the first action of the object called NAME")
    ap.add_argument("--role", metavar="ROLE", help="with --click or --set-value: only an object of this role (\"page tab\"), for a name two objects share")
    ap.add_argument("--within", metavar="ROLE", help="with --click or --set-value: look only under the first object of this role (\"dialog\"), or of this role and name (\"frame=Settings\")")
    ap.add_argument("--set-value", nargs=2, metavar=("NAME", "NUMBER"), help="set the slider called NAME to NUMBER through the Value interface")
    ap.add_argument("--select", nargs=3, metavar=("NAME", "START", "END"), help="select START..END (characters) in the field called NAME; START = END moves the caret")
    ap.add_argument("--focused", action="store_true", help="print only the object that has the focus")
    ap.add_argument("--listen", type=float, metavar="SECONDS", help="print the announcements (live regions) made in SECONDS")
    args = ap.parse_args()

    Atspi.init()
    if args.listen:
        heard = []

        def announced(event):
            source = event.source
            app = source.get_application()
            if args.app.lower() not in ((app.get_name() if app else "") or "").lower():
                return
            # detail1 is the politeness: 1 polite, 2 assertive.
            manner = {1: "polite", 2: "assertive"}.get(event.detail1, str(event.detail1))
            line = f"{event.type} {manner} from {source.get_role_name()} {json.dumps(source.get_name())}: {json.dumps(event.any_data)}"
            heard.append(line)
            print(line, flush=True)

        listener = Atspi.EventListener.new(announced)
        listener.register("object:announcement")
        print(f"listening for {args.listen:g} s", flush=True)
        GLib.timeout_add(int(args.listen * 1000), Atspi.event_quit)
        Atspi.event_main()
        listener.deregister("object:announcement")
        print(f"{len(heard)} announcement(s)")
        return 0
    desktop = Atspi.get_desktop(0)
    apps = []
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if app is not None and args.app.lower() in (app.get_name() or "").lower():
            apps.append(app)

    if args.within:
        role, _, name = args.within.partition("=")
        apps = [root for root in (find_role(app, role, name or None) for app in apps) if root is not None]
        if not apps:
            print(f"no object of role {args.within!r}", file=sys.stderr)
            return 1

    if args.set_value:
        name, number = args.set_value[0], float(args.set_value[1])
        for app in apps:
            node = find(app, name, args.role)
            if node is None:
                continue
            value = node.get_value_iface()
            if value is None:
                print(f"{name!r} has no value interface", file=sys.stderr)
                return 1
            print(f"value of {name!r} to {number:g}: {Atspi.Value.set_current_value(value, number)}")
            return 0
        print(f"no object called {name!r}", file=sys.stderr)
        return 1

    if args.click:
        for app in apps:
            node = find(app, args.click, args.role)
            if node is None:
                continue
            action = node.get_action_iface()
            if action is None or action.get_n_actions() == 0:
                print(f"{args.click!r} has no action", file=sys.stderr)
                return 1
            print(f"{action.get_action_name(0)} on {args.click!r}: {action.do_action(0)}")
            return 0
        print(f"no object called {args.click!r}", file=sys.stderr)
        return 1

    if args.select:
        name, start, end = args.select[0], int(args.select[1]), int(args.select[2])
        for app in apps:
            node = find(app, name)
            if node is None:
                continue
            text = node.get_text_iface()
            if text is None:
                print(f"{name!r} has no text interface", file=sys.stderr)
                return 1
            if start == end:
                print(f"caret of {name!r} to {start}: {Atspi.Text.set_caret_offset(text, start)}")
            elif Atspi.Text.get_n_selections(text) > 0:
                print(f"selection of {name!r} to {start}..{end}: {Atspi.Text.set_selection(text, 0, start, end)}")
            else:
                print(f"selection of {name!r} to {start}..{end}: {Atspi.Text.add_selection(text, start, end)}")
            return 0
        print(f"no object called {name!r}", file=sys.stderr)
        return 1

    trees = [walk(app) for app in apps]
    if args.focused:
        hits = []

        def focused(tree, path):
            here = path + [tree["role"] + (" " + json.dumps(tree["name"]) if "name" in tree else "")]
            if "focused" in tree["states"]:
                hits.append((here, tree))
            for child in tree.get("children", []):
                focused(child, here)

        for tree in trees:
            focused(tree, [])
        for path, tree in hits:
            print(" > ".join(path[:-1]))
            print(outline({k: v for k, v in tree.items() if k != "children"})[0])
        if not hits:
            print("nothing has the focus")
        return 0
    if args.json:
        with open(args.json, "w") as f:
            json.dump(trees, f, indent=1)
            f.write("\n")
    print(f"{len(trees)} application(s) on the accessibility bus")
    for tree in trees:
        print("\n".join(outline(tree)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
