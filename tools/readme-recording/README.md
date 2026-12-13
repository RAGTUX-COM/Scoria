# README recordings

The GIFs and stills in `docs/img/app` are real sessions of Scoria on the `docs/scoria-demo`
vault, driven over the control socket (`--control`) and captured one step at a time.

`record.sh` starts a private headless sway session (one 2× output, a wallpaper as its background,
Scoria floating in it with a margin on every side), launches a release build on a scratch copy of
the vault with its own settings folder, and runs the clips. There are two kinds.

`tour`, `media`, `search` and `editing` are stepped: each `clip_*.py` drives the app with `rec.py`
(open, command, keys, type, click, scroll) and grabs a frame with grim after each step, and
`compose.py` scales the frames and encodes a GIF with ffmpeg. Frames that carry a name are also
written as PNG stills (`search.png`, `autocomplete.png`), and `still()` takes one that is not in
the GIF (`workspace.png`). The app runs with `SCORIA_CARET_BLINK=0`, a solid caret, so a frame
never catches the caret in the off half of its blink.

`hero`, the README's first image, is filmed in real time: `live.py` runs wf-recorder on the
output while `clip_hero.py` presses keys and moves the pointer at a person's pace, without waiting
for the app, and logs every key, typed letter and pointer position with its time.
`compose_live.py` cuts the film to the clip, scales it to 20 frames a second, and draws two things
on it from that log: the keycaps in the band under the window, and the pointer, which the
compositor cannot film because the events reach Scoria over the control socket and not through a
seat. gifsicle, when it is on PATH, then shrinks the GIF. `SCORIA_REC_SNAP=1` runs the clip
without filming and leaves a still of each stage in the work folder, for working out coordinates.

The app dlopens wayland at run time, so on NixOS the recording needs `shell.nix`'s libraries as
well as the capture tools; without them Scoria dies with `NoWaylandLib` before the socket appears.
`SCORIA_LIBS` hands them to Scoria alone: exported as `LD_LIBRARY_PATH` for the whole script they
can break ffmpeg, which comes from another nixpkgs with its own libraries.

```
cargo build --release -p scoria
export SCORIA_LIBS=$(nix-shell shell.nix --run 'echo $LD_LIBRARY_PATH')
tools="sway grim wf-recorder ffmpeg imagemagick gifsicle 'python3.withPackages (ps: [ ps.pillow ])'"
nix-shell -p $tools --run 'tools/readme-recording/record.sh'                      # every clip
nix-shell -p $tools --run 'tools/readme-recording/record.sh hero'                 # one clip
nix-shell -p $tools --run 'tools/readme-recording/record.sh ~/wallpaper.png tour' # your own wallpaper
```

With no wallpaper named, `wallpaper.py` draws one in the marks' own inks; a
`tools/readme-recording/wallpaper.png`, if you put one there, is used instead. A clip that zooms
or resizes must put things back: the session is shared, and `hero` runs last because it moves the
window and leaves a split behind.

Nothing on the real desktop is touched or captured: the session is headless, so it works with the
monitors asleep and with other windows in front. `ctl.py` is a one-shot socket client for poking at
the running app (`ctl.py state '{"rows": 20}'`). Pointer coordinates are window-local; `rec.py`'s
are 24 px further in on both axes, a leftover of the shadow margin the window once had, while
`live.py`'s are the socket's own.
