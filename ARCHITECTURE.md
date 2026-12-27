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
├── cache.rs         # Owner-checked, bounded semantic snapshots
├── collect/
│   ├── mod.rs       # Parallel collector orchestrator (std::thread::scope)
│   ├── status.rs    # Exit code, root UID, background job count
│   ├── env.rs       # Conda (CONDA_DEFAULT_ENV incl. base) & Python VIRTUAL_ENV
│   ├── context.rs   # user@host (SSH / root / DEFAULT_USER mismatch)
│   ├── dir.rs       # ~-relative path, deep paths …/a/b/c, compact …/c
│   ├── process.rs   # Timed process group, pipe drain and reaping
│   ├── toolchain.rs # Project markers, version selector fingerprint and probes
│   └── git.rs       # Direct .git/HEAD & state file reader + bounded-timeout porcelain=v2 parser
└── shell/
    ├── mod.rs
    ├── async.zsh    # Embedded FD lifecycle and ZLE callback
    └── zsh.rs       # `agnost init zsh` script generator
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
- `agnost init zsh [--sync | --fast] [--theme <name>] [--separator <style>] [--transient] [--single-line]`: emits Zsh hook code.
- `agnost preview [--separator <style>]`: renders a live visual gallery of all 4 palettes and states in raw terminal mode.
- `agnost doctor`: checks terminal environment (`TERM`, `COLORTERM`, UTF-8 locale, font glyph test strip, `DEFAULT_USER`, `CONDA_CHANGEPS1`) and measures live `render` execution time in milliseconds.

---

## Phase 2 Architecture Extensions

### 5. Optional Configuration File (`~/.config/agnost/config.toml`)

`agnost` remains zero-config out of the box, while optionally loading a lightweight TOML configuration file without adding heavy `serde`/`toml` crate trees.

- **Discovery Precedence**:
  1. Explicit CLI `--config <path>`
  2. `$AGNOST_CONFIG` (if non-empty)
  3. `$XDG_CONFIG_HOME/agnost/config.toml` (if `$XDG_CONFIG_HOME` is non-empty)
  4. `$HOME/.config/agnost/config.toml`
  *(Missing default config file is silently ignored; an explicitly passed `--config` or `$AGNOST_CONFIG` that does not exist or fails syntax validation is reported cleanly.)*
- **Setting Precedence**:
  `Explicit CLI flags > Environment variables (AGNOST_THEME, AGNOST_ASCII) > config.toml > Built-in defaults`.
- **Supported Schema**:
  ```toml
  theme = "polish-dark"          # polish-dark | nord | catppuccin | solarized
  separator = "auto"             # auto | sharp | round | ascii
  color_mode = "auto"            # auto | truecolor | ansi256
  layout = "two-line"            # two-line | single-line
  sync = false                   # init zsh only; true waits for Full
  transient = false
  show_conda_base = true
  show_time = true
  threshold_ms = 2000
  git_timeout_ms = 150

  # Ordered active segments (replaces upstream AGNOSTER_PROMPT_SEGMENTS; omit any to disable)
  segments = ["status", "env", "toolchain", "context", "dir", "git"]

  [dir]
  max_depth = 4                  # Truncate primary display when components > max_depth
  truncate_to = 3                # Keep last N components in primary truncated form
  compact_to = 1                 # Keep last N components in narrow responsive fold

  [toolchains]
  enabled = false                # Opt-in pure-text project toolchain version block
  detect = ["rust", "node", "go"]
  timeout_ms = 100

  [palette]
  # Override any color slot on top of the selected base theme using "#RRGGBB"
  # (auto-mapped to nearest xterm-256 index)
  # dir_bg = "#005f87"
  # toolchain_bg = "#3b4252"
  # toolchain_fg = "#eceff4"
  ```
- **CLI Subcommand**:
  - `agnost config default`: prints a commented default `config.toml` template.
  - `agnost config check`: validates and displays the active resolved configuration.
  - For a new file with the default XDG location, create `~/.config/agnost`
    and run `agnost config default > ~/.config/agnost/config.toml`. To opt in
    to Rust, Node and Go, set `[toolchains]`'s `enabled = true` and retain
    `"toolchain"` in `segments`.

### 6. Snapshot Cache & Opt-in Project Toolchains (`src/cache.rs`, `src/collect/toolchain.rs`)

- **Cache**: first nonempty `AGNOST_CACHE_DIR`, `XDG_CACHE_HOME/agnost`, or
  `${TMPDIR:-/tmp}/agnost-<euid>`. Create with `0700`, reject symlinked,
  wrong-owner or group/world-writable directories, then pin the directory FD.
  Read only owned, non-writable-by-others regular files with `O_NOFOLLOW | O_NONBLOCK`,
  at most 16 KiB including the `agnost-v1` header. Publish via `0600` exclusive
  temporary file and `renameat`. Invalid entries and I/O errors are misses.
  Persist only semantic fields; never cache colors, glyphs or shell escapes.
- **Fast** (`render --fast`, target <0.2 ms in-process): no subprocesses.
  Discover a worktree once, honor hide-status, and read operations live. Key Git
  by canonical Git directory and untracked policy. Apply status marks and exact
  tag only when both the ref and full 40/64-hex OID match. Resolve detached HEAD,
  worktree/common loose refs, then bounded common `packed-refs`; unborn branches
  have no OID. An unreadable or oversized ref bypasses prediction.
- **Full** (default): run porcelain v2 status and optional detached exact-tag
  lookup on one Git budget. Only successful status can publish a snapshot.
  The caller can probe tools concurrently with the Git worker.
- **Tools**: require both `toolchains.enabled` and the `toolchain` segment.
  Search from cwd through the nearest worktree root, home or filesystem root.
  Respect `detect` order. Key versions by executable path, target, nanosecond
  mtime, size, bounded project pin contents and manager environment overrides.
  Fast shows cached versions only. Full probes misses only, sharing one
  `toolchains.timeout_ms` budget using the same process-group runner as Git.
- **Refresh contract**: `CollectedPrompt.needs_refresh` is true only for Fast
  with visible Git (even on a hit) or a detected, installed tool missing its
  version. `render --with-refresh-hint` prefixes `1\n` or `0\n` to the normal
  payload. With `--zsh-frame`, the payload still starts with the optional
  transient prefix and its newline. Full never schedules another refresh.

### 7. Zsh Two-Phase `zle -F` Async Refresh (`src/shell/zsh.rs`, `src/shell/async.zsh`)

`init zsh` selects the scheduling policy at init time. Explicit `--fast`
(snapshot only) and `--sync` (Full only) are mutually exclusive and override
`sync` in the file. Otherwise use two phases in interactive ZLE with the
line-finish hook and `zsh/system`, falling back to synchronous Full. Render
settings continue to reload on each invocation.

1. `_agnost_precmd` saves `$?` first, disconnects the previous reader, marks
   the line active and increments `_AGNOST_GEN`. It consumes the preexec
   timer once and captures jobs and columns **before** process substitution.
   Both renders share one argument array. The foreground call adds `--fast
   --with-refresh-hint` to `render --shell zsh --zsh-frame`. Split only the
   hint and transient prefix lines, leaving the prompt intact. Use the fixed
   `PROMPT='${_AGNOST_PROMPT}'` reference, never `eval` rendered text.
2. Only hint `1` starts Full via `<(...)`. Associate the reader with this
   generation and install `zle -F`. Registration failure closes the reader
   and keeps the first frame. `_agnost_async_cb` checks the FD and accumulates
   bytes using one `sysread -t 0` per wakeup, even on hangup. At EOF it
   unregisters and closes the FD, discards stale, finished and incomplete
   frames, and updates the history prefix. Only a changed prompt calls
   `zle .reset-prompt`; the callback never assigns `BUFFER` or `CURSOR`.
3. `line-finish` marks the line finished and cancels the reader before any
   optional transient fold. Re-init also cancels without resetting the
   generation. Cancellation does not wait for or signal the worker: bounded
   probes can finish and populate snapshots; Zsh reaps the substitution.

Real Zsh PTY tests cover slow Git, warm no-op refreshes, mid-edit cursor
position, rapid `cd`, duration/exit preservation and FD/process cleanup.
Release CLI measurements (P50 / P95 ms, 100 warm samples, macOS arm64,
init-selected Git; excludes ZLE drawing) target a sub-2 ms median first frame:

| Dirty worktree | Fast + hint | Full |
| --- | ---: | ---: |
| 1 tracked file | 1.564 / 1.657 | 5.652 / 6.142 |
| 5,000 tracked files | 1.583 / 1.778 | 84.056 / 85.680 |

See [release latency](README.md#release-latency) for methodology and reproduction.
