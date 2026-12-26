# CODE RULES (in force since 26.12.2026, Kacper's words)

1. **Each function = a separate Rust file.** A file has one responsibility and a
   name from that responsibility (`screens.rs`, `windows.rs`, `launch.rs`, …).
   We do not dump "everything" into `main.rs` or into one `util.rs` bag.
   A file may have 20–300 lines; bigger = split it.
2. **No frills and no options just in case.** "Light, working and done" — we do
   exactly what is in the requirements (`docs/REQUIREMENTS.md`), new things are
   added only when needed.
3. **Zero guessing — measurement.** Every claim about a component has a source:
   `file:line` (e.g. sway `input-manager.c:432`) or a command and its result
   (`pkg search sway`). In code: an error instead of a silent assumption.
4. **One result shape.** Everything comes back as `ToolResult { ok, data, error }`
   — an error is also a result, with a code (`no_window`, `missing_component`,
   …).
5. **Logic separated from the world.** Parsing sway responses, movement
   mathematics, the DSL — pure functions, tested without a compositor
   (`--selftest`, `cargo test`). External processes (grim, tesseract) and
   Wayland only in thin functions at the edge.
6. **No shell in the code.** We start programs through `Command::new` (no
   `sh -c`); arguments as a list, not a glued string.
7. **Names**: identifiers in code in English (`Screen`, `Window`, `Action`),
   user-facing texts and documentation in English. No emoji.
8. **A comment says why, not what.** Lines of code describe themselves; a
   comment stays where there is a pitfall (e.g. "rect in sway is already
   global").
9. **A test for every module** — at least one success case (happy path) and one
   edge case; on external hardware we do not test through mocks pretending to be
   the whole world, only narrowly (`cargo test` + `--selftest`).
10. **README and docs together with the code.** A new feature = an entry in
    `docs/TOOLS.md` and a row in the table in `README.md`; a new stage = a step
    in `docs/ROADMAP.md`.
11. **Commit every change** — one commit = one piece of work, description in
    English (what and why). We do not commit `target/` or temporary files
    (`.gitignore`).
12. **Honest about the state.** A stage-3 feature does not pretend to work: it
    returns `unsupported` with the stage number, and the README says what is
    verified live and what is only `cargo test`.

## Order of work (where a new project starts)

1. `README.md` (what it is, why, how it stands) + `docs/REQUIREMENTS.md` (what
   we want).
2. `docs/ARCHITECTURE.md` (building blocks, who talks to whom, pitfalls).
3. `docs/PROTOCOL.md` (what goes to the agent) and `docs/TOOLS.md` (API).
4. `docs/ROADMAP.md` (stages with an "it works" criterion).
5. Skeleton `src/` one file per function + `--selftest` + `cargo test`.
6. First working stage (here: sway IPC + `wm_windows` + `wm_launch`).
7. Local commit; push to GitHub only after Kacper's word.
