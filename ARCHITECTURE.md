# `agnost` Architecture & Engineering Specification

`agnost` is a high-performance, zero-clutter segmented prompt engine written in Rust — a modern ground-up rewrite inspired by [`agnoster/agnoster-zsh-theme`](https://github.com/agnoster/agnoster-zsh-theme).

## Design Goals

1. **Sub-5ms Latency & Never-Freeze Guarantee**: Eliminate shell `fork/exec` storms via a single compiled Rust binary with parallel `std::thread::scope` collectors, zero-process `.git/HEAD` metadata parsing, and bounded-timeout `git status --porcelain=v2 --branch`.
2. **Declarative Segment Pipeline**: Replace stateful streaming (`CURRENT_BG` + `echo -n`) with a pure three-stage pipeline: `Collectors -> Segment IR -> Responsive Layout & Skin Renderer`.
3. **TrueColor Curated Aesthetics & Font Fallback**: Ship 4 tuned TrueColor (with 256-color fallback) palettes (`polish-dark`, `nord`, `catppuccin`, `solarized`) and 3 separator skins (`sharp`, `round`, `ascii` zero-font fallback), completely free of cartoon emojis.
4. **First-Class Zsh Experience**: Two-line left-aligned input (`╭─` / `╰─❯`), seamless Conda (including `base`) & Python `venv` block integration, CJK-accurate right-aligned slow-command duration & clock, and optional `--transient` history folding.

---

## Module Layout

```text
src/
├── main.rs          # CLI entry point (clap): render, init, preview, doctor
├── config.rs        # ThemeName, SeparatorStyle, ColorMode, RenderOptions
├── style.rs         # Color (Rgb + ansi256 pair), shell-aware ANSI formatter (zsh %{...%} vs raw)
├── theme.rs         # Built-in palettes (polish-dark, nord, catppuccin, solarized) & separator glyphs
├── segment.rs       # Declarative Segment IR (Segment, SegmentKind, Priority, short_spans)
├── render.rs        # Segment chain transitions, unicode-width CJK measurement, responsive two-line layout
├── collect/
│   ├── mod.rs       # Parallel collector orchestrator (std::thread::scope)
│   ├── status.rs    # Exit code, root UID, background job count
│   ├── env.rs       # Conda (CONDA_DEFAULT_ENV incl. base) & Python VIRTUAL_ENV
│   ├── context.rs   # user@host (SSH / root / DEFAULT_USER mismatch)
│   ├── dir.rs       # ~-relative path, deep paths …/a/b/c, compact …/c
│   └── git.rs       # Direct .git/HEAD & state file reader + bounded-timeout porcelain=v2 parser
└── shell/
    ├── mod.rs
    └── zsh.rs       # `agnost init zsh [--transient]` script generator
```

---

## Detailed Specifications

### 1. Palettes (`src/theme.rs`)

Each color carries both an exact 24-bit RGB tuple and a curated xterm-256 fallback index:

- **`polish-dark` (Default)**:
  - Frame (`╭─` / `╰─`): `#585858` (`240`)
  - Input chevron `❯`: OK `#5fd787` (`78`), Error `#ff5f5f` (`203`)
  - Status Error: bg `#af5f5f` (`131`), fg `#eeeeee` (`255`)
  - Status Neutral (jobs/root): bg `#303030` (`236`), fg `#eeeeee` (`255`), root accent `#ffd75f` (`221`), job accent `#87afd7` (`110`)
  - Virtualenv / Conda: bg `#5f5f87` (`60`), fg `#eeeeee` (`255`)
  - Context (`user@host`): bg `#3a3a3a` (`237`), fg `#d0d0d0` (`252`)
  - Directory: bg `#005f87` (`24`), fg `#eeeeee` (`255`)
  - Git Clean: bg `#5faf5f` (`71`), fg `#080808` (`232`)
  - Git Dirty: bg `#d7af5f` (`179`), fg `#080808` (`232`)
  - Right Duration: fg `#d7af5f` (`179`); Right Clock & Divider `│`: fg `#6c6c6c` (`242`)
- **`nord`**: Arctic muted palette (`#3b4252`, `#5e81ac` dir, `#a3be8c` clean git, `#ebcb8b` dirty git, `#b48ead` env, `#bf616a` error).
- **`catppuccin`** (Mocha): (`#89b4fa` dir / `#1e1e2e` fg, `#a6e3a1` clean git, `#f9e2af` dirty git, `#cba6f7` env, `#f38ba8` error).
- **`solarized`** (Dark): (`#268bd2` dir / `#fdf6e3` fg, `#859900` clean git, `#b58900` dirty git, `#6c71c4` env, `#dc322f` error).

### 2. Separator Skins & Automatic Font Fallback

- **`sharp` (Default)**:
  - Open: none; Transition diff-bg: `\u{e0b0}` (``); Transition same-bg: `\u{e0b1}` (``); Close: `\u{e0b0}` (``)
  - Frame: `╭─` / `╰─`, Prompt: `❯`
  - Symbols: Error `✘`, Root `#`, Jobs `⚙`, Branch `` (`\u{e0a0}`), Tag `◈`, Detached `➦`, Ahead `⇡`, Behind `⇣`, Dirty `±`, Staged `✚`, Divider `│`, Ellipsis `…`
- **`round` (Capsule)**:
  - Open: `\u{e0b6}` (``, colored with first segment's bg on default bg); Transition diff-bg: `\u{e0b4}` (``); Transition same-bg: `\u{e0b5}` (``); Close: `\u{e0b4}` (``)
  - Frame & symbols same as `sharp`
- **`ascii` (Zero-patched-font fallback)**:
  - Automatically selected when `--separator auto` detects `TERM == "linux"` or `TERM == "dumb"` or `AGNOST_ASCII=1`, or explicitly via `--separator ascii`.
  - Open: `[`; Transition diff-bg: `>`; Transition same-bg: `|`; Close: `>` (or clean bg blocks with `>` transition)
  - Frame: `+-` / `'-`, Prompt: `>`
  - Symbols: Error `x`, Root `#`, Jobs `*`, Branch `@`, Tag `tag:`, Detached `#`, Ahead `^`, Behind `v`, Dirty `*`, Staged `+`, Divider `|`, Ellipsis `...`

### 3. Responsive Layout & Zsh Escaping (`src/render.rs`)

- **Zsh Mode (`--shell zsh`)**:
  - Every ANSI SGR sequence `\x1b[...m` MUST be wrapped in `%{...%}`.
  - Every literal `%` inside dynamic segment text (directory names, git branches, env names) MUST be escaped to `%%` so Zsh `PROMPT_SUBST` / prompt expansion never misinterprets user text.
- **Visible Width**:
  - Computed via `unicode_width::UnicodeWidthStr::width` on the unescaped plain text (accurate to 2 columns per CJK character).
- **Responsive Folding**:
  - Available columns on Line 1 = `cols.saturating_sub(1)` (1-column right margin matching Zsh `ZLE_RPROMPT_INDENT`).
  - Step 1: Primary segment text + full right info (`duration │ HH:MM`). Directory paths deeper than 4 components (including `~` or `/`) already show the last 3 after `…/`.
  - Step 2 (if overflow): Switch segments with `short_spans` to compact mode. Paths with > 2 components become `…/last`; Git branch/tag names over 20 characters keep the first 16 plus the skin's ellipsis, marks and operation.
  - Step 3 (if still overflow): Drop wall-clock time, keep slow-command duration if present.
  - Step 4 (if still overflow): Omit right-hand info, then remove oversized and low-priority blocks as necessary.

### Stage 2 collection boundary (Unix)

`CollectInput::from_process()` reads live system and environment metadata. The
caller supplies shell-only state (exit code, jobs, duration). `collect` uses at
most one scoped Git worker while the caller builds the other segments and right
column. `CollectedPrompt` contains plain text, never ANSI or Zsh escapes.

Repository discovery, worktree pointers, local `oh-my-zsh.hide-status`, HEAD
and operation files are read without spawning Git. Status and optional exact
tag lookup share one `git_timeout` (150 ms by default). The worker drains the
pipe with `poll`, kills the private process group on timeout and reaps its
child. Failed status discards partial marks; failed tag lookup preserves
completed status. This is a subprocess budget, not a hard limit on filesystem
access, process creation, scheduling or reaping.

### 4. CLI Commands (`src/main.rs`)

- `agnost render`: renders the prompt string for the current working directory and shell state.
- `agnost init zsh [--theme <name>] [--separator <style>] [--transient] [--single-line]`: emits Zsh hook code.
- `agnost preview [--separator <style>]`: renders a live visual gallery of all 4 palettes and states in raw terminal mode.
- `agnost doctor`: checks terminal environment (`TERM`, `COLORTERM`, UTF-8 locale, font glyph test strip, `DEFAULT_USER`, `CONDA_CHANGEPS1`) and measures live `render` execution time in milliseconds.
