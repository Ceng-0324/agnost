# agnost

> A fast, zero-clutter segmented prompt engine in Rust — modern rewrite of [`agnoster-zsh-theme`](https://github.com/agnoster/agnoster-zsh-theme).

**Stage 1:** The rendering library is ready. See [`src/lib.rs`](src/lib.rs) for a
minimal example and run `cargo test` to check it. The binary currently exposes
only `--help` and `--version`. Live collectors (Stage 2), Zsh hooks and CLI
commands (Stage 3) are planned; the latency target below is not yet measured.

## Why `agnost`?

The original `agnoster-zsh-theme` pioneered contextual Powerline prompts, but suffered from synchronous `git` subprocess storms, stateful `echo -n` rendering, fixed 8-color dependency on terminal Solarized profiles, and broken glyphs on bare SSH/TTY terminals.

`agnost` rebuilds the core concept in Rust:

- **Sub-5ms Execution & Timeout-Guarded Git**: Parallel collectors, direct `.git/HEAD` inspection, and single-pass `git status --porcelain=v2` with timeout protection so large monorepos never freeze your cursor.
- **Declarative Segment Pipeline**: Clean separation of data collection, semantic Segment IR, and responsive width-aware layout (including accurate CJK column alignment).
- **4 Built-in TrueColor Themes**: `polish-dark` (default), `nord`, `catppuccin`, and `solarized` (with automatic 256-color fallback).
- **3 Separator Skins + Auto ASCII Fallback**: `sharp` (``), `round` (`...`), and `ascii` (`>`) for bare TTY/SSH sessions without patched fonts.
- **Zero Cartoon Emojis & Seamless Conda/Venv**: Absorbs Conda (including `base`) and Python `venv` cleanly into a dedicated segment without `(base)` text prefixes or emoji clutter.
- **Optional Transient Prompt**: `eval "$(agnost init zsh --transient)"` folds previous prompts into a crisp `❯ command` line after execution.

*(Legacy pure-Zsh prototype is preserved in [`legacy/agnoster-polish.zsh-theme`](legacy/agnoster-polish.zsh-theme).)*
