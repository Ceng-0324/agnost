# agnost

> A fast, zero-clutter segmented prompt engine in Rust — modern rewrite of [`agnoster-zsh-theme`](https://github.com/agnoster/agnoster-zsh-theme).

**Stage 2:** Live Unix collectors and the renderer are ready. See
[`src/lib.rs`](src/lib.rs) for the `CollectInput::from_process()` → `collect`
→ `render` example. The binary still exposes only `--help` and `--version`;
CLI commands, Zsh hooks and transient history integration are Stage 3.

## Verification

Run `cargo test` with Git installed. Tests create disposable repositories and
a local bare remote; no network or changes to the process environment are needed.
To time the library in release mode:

```sh
cargo test --release --test collect latency -- --ignored --nocapture
```

This measures a live input snapshot, collection and 120-column Zsh rendering
after three warm-ups per case. It includes Git startup, not shell hooks or
`agnost` startup. The 5 ms target depends on the Git executable and repository;
on macOS, compare with `PATH="$(dirname "$(xcrun --find git)"):$PATH"` prefixed
to the command to measure the selected developer tools' Git directly.

## Why `agnost`?

The original `agnoster-zsh-theme` pioneered contextual Powerline prompts, but suffered from synchronous `git` subprocess storms, stateful `echo -n` rendering, fixed 8-color dependency on terminal Solarized profiles, and broken glyphs on bare SSH/TTY terminals.

`agnost` rebuilds the core concept in Rust:

- **Timeout-Guarded Git**: One worker reads `.git/HEAD` directly and runs `git --no-optional-locks status --porcelain=v2 --branch`. Status and optional detached-tag lookup share a configurable 150 ms subprocess budget. If status fails or times out, the ref and operation remain visible without change marks; clean coloring then does **not** certify a clean tree.
- **Declarative Segment Pipeline**: Clean separation of data collection, semantic Segment IR, and responsive width-aware layout (including accurate CJK column alignment).
- **4 Built-in TrueColor Themes**: `polish-dark` (default), `nord`, `catppuccin`, and `solarized` (with automatic 256-color fallback).
- **3 Separator Skins + Auto ASCII Fallback**: `sharp` (``), `round` (`...`), and `ascii` (`>`) for bare TTY/SSH sessions without patched fonts.
- **Zero Cartoon Emojis & Seamless Conda/Venv**: Absorbs Conda (including `base`) and Python `venv` cleanly into a dedicated segment without `(base)` text prefixes or emoji clutter.
- **Transient Renderer**: `render_transient` supplies the short `❯ ` prefix for the planned Zsh history hook.

*(Legacy pure-Zsh prototype is preserved in [`legacy/agnoster-polish.zsh-theme`](legacy/agnoster-polish.zsh-theme).)*
