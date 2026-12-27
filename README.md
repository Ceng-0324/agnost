# agnost

A two-line Zsh prompt written in Rust, inspired by [agnoster](https://github.com/agnoster/agnoster-zsh-theme).
The top line shows status, Python environments, user/host, directory and Git,
with slow-command duration and the clock on the right. Input starts at `╰─❯ `.
The layout counts CJK display columns and folds long paths and refs before
hiding the clock or dropping segments.

## Install and try it

From this checkout on Unix, with a Rust toolchain supporting edition 2024:

```sh
cargo install --locked --path .
# Ensure ~/.cargo/bin is on PATH.
agnost preview
agnost doctor
```

Add this to `~/.zshrc`, after shell framework setup and before activating
Python environments. Disable competing prompt themes first.

```zsh
export DEFAULT_USER="$USER"  # optional: hide local user@host except for root
eval "$(agnost init zsh)"
```

Start a new Zsh or source the line in the current session. To try it without
installing, run `cargo build --release` and use `./target/release/agnost` instead
of `agnost` from the checkout. The generated hooks remember the absolute path;
regenerate them after moving the binary.

`agnost init zsh --transient` or `transient = true` folds submitted lines to
`❯ command` with the original prompt's success/error color. Each `precmd` runs
one `agnost render` for the full prompt and optional history prefix. ZLE starts
**no subprocess on submission** and leaves `accept-line` and signal handlers
alone. Re-running init replaces agnost's hooks.

## Optional config file

No file is required. To get started without overwriting an existing config:

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/agnost"
mkdir -p "$dir"
test -e "$dir/config.toml" || agnost config default > "$dir/config.toml"
agnost config check
```

`render`, `init zsh`, `preview`, `doctor` and `config check` look for
`--config PATH`, then nonempty `$AGNOST_CONFIG`, then
`${XDG_CONFIG_HOME:-$HOME/.config}/agnost/config.toml`. Only a missing
implicit file is ignored. `config check` prints the active source and
settings; `config default` ignores the current configuration entirely.

Explicit flags take precedence over `AGNOST_THEME` and `AGNOST_ASCII=1`,
then the file, then built-ins. Zsh forwards only explicit overrides; a relative
`--config` path is anchored at init time. **Edit the file and press Enter** to
reload, including history folding and colors. If validation fails, the hook
prints the diagnostic and uses `> ` until the file is fixed.

```toml
theme = "nord"
segments = ["status", "env", "git", "dir"]
show_time = false

[dir]
max_depth = 4
truncate_to = 3
compact_to = 1

[palette]
dir_bg = "#005f87"  # automatic nearest xterm-256 fallback
```

- `segments` sets left-to-right order. First occurrence wins; `[]` hides all
  left blocks. Omitted segments are not collected, so removing `"git"` skips
  its worker and commands entirely. The `"toolchain"` slot and `[toolchains]`
  settings (`enabled`, `detect` for `rust`/`node`/`go`, `timeout_ms`) are
  reserved; this stage does not run version probes.
- Directory counts are positive integers. `~` or `/` counts as one component.
  Deep paths keep the last `truncate_to` components after `…/`; responsive
  folding keeps `compact_to` when it reduces the displayed component count.
- Any [palette field](src/theme.rs) accepts `"#RRGGBB"` on top of the selected
  theme. The gallery applies overrides to each example theme.
- The supported TOML subset is a UTF-8 regular file up to 256 KiB: bare keys,
  single- or double-quoted names/colors without escapes, booleans, unsigned
  decimal integers, and string arrays (multiline and trailing commas allowed).
  `#` starts comments outside quotes. Unknown keys, duplicate keys/tables and
  malformed values are errors with `path:line` diagnostics.

## Customize

`agnost init zsh` and `agnost render` share these options:

| Option | Values and defaults |
| --- | --- |
| `--config` | Explicit path to a config file. |
| `--theme` | `polish-dark` (default), `nord`, `catppuccin`, `solarized`. A valid `AGNOST_THEME` supplies the default. |
| `--separator` | `auto` chooses `sharp` (``), or `ascii` (`>`) for `TERM=linux`, `TERM=dumb` or `AGNOST_ASCII=1`. Choose `round` for `…`. |
| `--color-mode` | `auto` uses `truecolor` for `COLORTERM` containing `truecolor` or `24bit`, otherwise `ansi256`. Both can be forced. |
| `--single-line` | Put input after the segments, without a right column. |
| `--no-conda-base` | Hide Conda `base`. By default the prompt includes Conda and Python venv names. |
| `--no-time` | Hide the clock but keep slow-command durations. |
| `--threshold-ms` | Show durations at or above this value (default `2000`). |
| `--git-timeout-ms` | Shared Git subprocess budget (default `150`); `0` skips subprocesses, not HEAD discovery. |

Init exports `CONDA_CHANGEPS1=false` and `VIRTUAL_ENV_DISABLE_PROMPT=1` to
avoid duplicate prefixes. SSH and root sessions retain `user@host`. For the
Powerline glyphs use a patched font, or select `--separator ascii`.

```sh
agnost preview --separator round --color-mode truecolor --cols 100
agnost render --shell raw --exit-code 127 --jobs 1 --duration-ms 3400 --cols 100
agnost doctor
```

- `preview` shows three example states per palette and compares all skins.
  Width defaults to `$COLUMNS`, otherwise 92 (80 for `render`).
- `render` writes **no final newline**. `--shell raw` emits terminal ANSI;
  the default `--shell zsh` marks nonprinting spans and doubles literal `%`.
  `render --transient` emits only the chevron without any collection.
  **Evaluate only `init zsh`, never `render` output.** With `PROMPT_SUBST`,
  the generated hook uses the fixed `PROMPT='${_AGNOST_PROMPT}'` reference,
  so paths, environment names and Git refs are data, not shell code.
- `doctor` reports the binary, terminal settings, UTF-8 locale hint, glyph
  strip, integration variables and Git paths. Its min/P50/max are **in-process**
  `collect + render` timings in the current directory (one warmup, ten runs).

## Git behavior

Set `AGNOST_GIT_BIN` to a trusted executable path **before** init to override
Git. Otherwise init resolves `whence -p git` once, keeping custom/Homebrew Git.
For `/usr/bin/git` on macOS it tries Command Line Tools, Xcode, then `xcrun
--find git` to avoid the developer tools launcher. Standalone `render` uses
`AGNOST_GIT_BIN` if nonempty, otherwise `git` on `PATH`.

One worker reads Git metadata directly and runs `git --no-optional-locks
status --porcelain=v2 --branch`. Detached HEAD exact-tag lookup shares the
same deadline. On status failure or timeout the ref and operation remain,
but **absence of change marks does not certify a clean tree**. The timeout
is not a hard bound on filesystem access, spawning, scheduling or reaping.

## Release latency

Measured on macOS 26.6 arm64, Rust 1.99.1, with a disposable one-file repo.
Each sample launches a new `agnost render --shell zsh --cols 120 --duration-ms 3400`
and captures its output through process exit. This includes process startup,
clap parsing, collection, Git when applicable, and rendering, not Zsh startup
or terminal repaint. Three warmups then 100 samples per row; times in ms.

| Working directory / Git | Min | P50 | P95 | Max |
| --- | ---: | ---: | ---: | ---: |
| Outside Git | 1.452 | 1.707 | 2.711 | 4.364 |
| Clean / init-selected Command Line Tools | 5.018 | 5.471 | 6.376 | 7.016 |
| Dirty / init-selected Command Line Tools | 4.908 | 5.354 | 6.855 | 12.694 |
| Dirty / PATH `/usr/bin/git` | 10.705 | 11.277 | 12.191 | 12.700 |

The direct Git path more than halved dirty-repo median latency here, but
Git-backed end-to-end medians still exceeded the 5 ms design target. Results
vary with the machine, repository and Git installation.

## Verify and reproduce

Tests need Git and Zsh (tested with 5.9, including `zsh/zpty`, `zsh/zselect`,
`zsh/datetime` and ZLE). They use disposable repositories and a private
`.zshrc`, not your shell configuration. No remote service is needed.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
# Process-inclusive table above:
cargo test --release --test cli end_to_end_latency -- --ignored --nocapture
# Library only, including a deliberately hanging Git:
cargo test --release --test collect latency -- --ignored --nocapture
```

See [architecture](ARCHITECTURE.md), the [library example](src/lib.rs), and
the [legacy pure-Zsh theme](legacy/agnoster-polish.zsh-theme).
