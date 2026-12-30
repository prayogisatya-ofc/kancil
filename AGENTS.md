# Working on Kancil

## Rules that protect user data

- Saving changes only what the user changed. The rest of the file stays byte for byte as it was, comments and unknown blocks included. `minimal_diff` in `src/tests.rs` checks this.
- Never write the value of a secret variable to a collection file.
- Never throw away edits without asking: closing a tab, reloading from disk, discarding in Git.
- Git commands shown in a form are the commands that run.

## Where things are

- `src/bru.rs`, `src/yaml.rs`: the two file formats. `src/model.rs` is what the rest of the program sees.
- `src/http.rs`, `src/script.rs`, `src/prelude.js`: sending, and Bruno's script API.
- `src/git.rs` runs the `git` program; `src/ui/gitui.rs` is its screen.
- `src/ui/w.rs`: shared widgets. `src/ui/varpop.rs`: the box under a variable. `src/ui/headers.rs`: header suggestions.
- `src/ui/icons.rs` and `assets/icons.ttf` come from `scripts/ikon.py`. Add icon names there.

## Interface

- One accent, turmeric yellow: the primary button, the selection, unsaved changes, and the hoof trail. Counts and icons are muted.
- Icons 16 px, small chevrons 14 px, all from Tabler.
- Text is plain Indonesian ("kamu"). A caption of one sentence has no full stop.

## Before a change is done

- `cargo test`, and look at the changed screen in the dark and the light theme.
- Update CHANGELOG.md. Write "tested" only for what ran.
