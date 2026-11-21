<!-- exact:begin (exact new writes this block; bun exact.mjs update rewrites it) -->
# dim-editor: an Exact app

`app.contract` is the view, `data/src/lib.rs` the data module (Rust), `app.test.contract` the tests, `app.json`
the manifest: set `app.name` and `app.id` before building. The app uses Exact at
`../../../../../../../Users/tsanyqudsi/src/exact` by path (`EXACT` overrides it).

This file is already in your instructions. Its data module's guide is ../../../../../../../Users/tsanyqudsi/src/exact/docs/reference.md, "Rust data sources". ../../../../../../../Users/tsanyqudsi/src/exact/docs/start-here-site.md (a site) or
../../../../../../../Users/tsanyqudsi/src/exact/docs/start-here.md is the only required reading. `bun exact.mjs contract vocab <name>` answers a
name (none: the card); `bun exact.mjs docs <heading words>` a guide's
section. Run `bun exact.mjs verify` when the features work, and `verify ios|android` at the end for a
phone app. When an iPhone app is ready to try, run `bun exact.mjs share` and send its link;
repeat for each change the person should see. `bun exact.mjs help` lists the verbs, including
app.json's `"commands"`.
`bun exact.mjs update` refreshes files. Native verbs (`ios`, `mac`, `linux`, `android`, `windows`)
name their platform in app.json on first use and build in a generated workspace;
`update --without <platform>` stops shipping it.
`bun ../../../../../../../Users/tsanyqudsi/src/exact/scripts/exact.mjs setup --check` names what a native build lacks.

Generated, so don't edit: `exact.mjs` and this block.

## Feedback (required)

When a doc was wrong or missing, a workaround was needed, something took several tries or a
command confused you, record it: `bun exact.mjs feedback note "<what happened>"`. It attaches
exact2's commit and the last exit code, never output or code. `bun exact.mjs feedback status` says
whether notes are sent and whether to keep a diary; under `never`, skip all of this.
<!-- exact:end -->

## dim

This is the dim editor for web and macOS. `RENCANA.md` tracks remaining work, and `SPIKE.md` records the prototype's findings. The data crate uses the dim SDK, `crates/dim` with its `map` and `edit` features, from this repo by path, and the shop example from `docs/examples/shop/`. Map logic and map text (in Indonesian and English) belong in the SDK, not in this app.

- Size map labels in map units (`13 * k`, where `k = 1 / zoom`), never with `scale`: on macOS a scaled label is a blurred bitmap.
- The map's layout is computed once with everything open (`data/src/view.rs`); zoom only decides what shows. Keep box positions independent of zoom.
- Colours: text, lines and fills name the platform's roles (`-exact-secondary-label`, `-exact-separator`, `-exact-tertiary-fill`); dim's own colours (the map, the vermilion mark, the logo) are tokens in `app.forma`; the code colours are `light-dark()` pairs on the `decoration`s. Write no other hex in `app.contract`, or dark mode breaks.
- Icons: `app.forma`'s `icons` give an SF Symbol for Apple and an SVG in `assets/icons/` for the web. The web tints an SVG only if it is filled paths in one colour, so draw a new icon in `scripts/icons.py` and run it, rather than writing a stroked SVG by hand.
- Edits on the map are planned by `dim::edit` (`crates/dim/src/edit/`) from the last texts that compiled (`DimEditor::valid`), checked by the compiler, then carried over to the texts being typed and kept in `Project`'s undo stack. Add a new edit there, not in this app.
- `dim::map::inspect` answers the side panels (the tree, an element, a flow, an arrow's relations) from the same compile as the map, kept in `DimEditor::valid`; `data/src/lib.rs` only turns its answers into shapes and its source spans into UTF-16 ranges.
- Use `bun run exact` for Exact commands so Rustup's shims resolve its toolchains. To look at the web build, run `bun run build && bun run start` and reload after a build. The dev loop kept rebuilding here because it saw `~/.cargo/registry` and Exact's `target/` change during its own builds.
- Run `moon run editor:test`, `editor:test-web` and `editor:test-mac` (or `bun run exact test web|macos` here) before calling a change done.
