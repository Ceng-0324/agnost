# agnost

A two-line Zsh, Bash and Fish prompt written in Rust, inspired by [agnoster](https://github.com/agnoster/agnoster-zsh-theme).
The top line shows status, Python environments, user/host, directory and Git,
with slow-command duration and the clock on the right. Input starts at `╰─❯ `.
The layout counts CJK display columns and folds long paths and refs before
hiding the clock or dropping segments.

## Install and try it

### Prebuilt binaries

Download the archive for your machine and `SHA256SUMS` from the **same**
[GitHub Release](https://github.com/Ceng-0324/agnost/releases).

| Platform | Target |
| --- | --- |
| macOS, Apple silicon | `aarch64-apple-darwin` |
| macOS, Intel | `x86_64-apple-darwin` |
| Linux, x86-64 (glibc 2.35+) | `x86_64-unknown-linux-gnu` |
| Linux, ARM64 (glibc 2.35+) | `aarch64-unknown-linux-gnu` |

In the download directory, set `tag` and `target` to match your files. This
checks just the selected archive before extracting it:

```sh
(
  set -e
  tag=v0.1.0
  target=x86_64-unknown-linux-gnu
  name="agnost-$tag-$target"
  checksum=$(awk -v file="$name.tar.gz" '$2 == file {print $1}' SHA256SUMS)
  if [ "$(uname -s)" = Darwin ]; then
    printf '%s  %s\n' "$checksum" "$name.tar.gz" | shasum -a 256 -c -
  else
    printf '%s  %s\n' "$checksum" "$name.tar.gz" | sha256sum -c -
  fi
  tar -xzf "$name.tar.gz"
  mkdir -p "$HOME/.local/bin"
  install -m 755 "$name/agnost" "$HOME/.local/bin/agnost"
)
```

Add `~/.local/bin` to `PATH`. The archive also includes the license, changelog,
README and standalone scripts in `completions/`.

### From source

With a Rust toolchain supporting edition 2024, install from a release tag or
from this checkout and put `~/.cargo/bin` on `PATH`:

```sh
cargo install --locked --git https://github.com/Ceng-0324/agnost --tag v0.1.0 agnost
# Or from the repository root:
cargo install --locked --path .
```

### Try it

```sh
agnost --version
agnost preview
agnost preview -i
agnost doctor
```

Choose your shell below. Install after shell framework setup and before
activating Python environments. Disable competing prompt themes first.

```zsh
# ~/.zshrc
export DEFAULT_USER="$USER"  # optional: hide local user@host except for root
eval "$(agnost init zsh)"
```

```bash
# ~/.bashrc (including macOS /bin/bash 3.2)
eval "$(agnost init bash)"
```

```fish
# ~/.config/fish/config.fish
if status is-interactive
    agnost init fish | source
end
```

Start a new shell or run the matching command in the current session. To try it without
installing, run `cargo build --release` and use `./target/release/agnost` instead
of `agnost` from the checkout. The generated hooks remember the absolute path;
regenerate them after moving the binary.

## Bash and Fish

Both wait for one Full render per prompt. Use `agnost init bash --fast` or
`agnost init fish --fast` for snapshots only. ZLE async refresh, `--sync` and
history folding are Zsh-specific. Bash and Fish ignore `--transient` and the
`sync` and `transient` config settings.

- Bash enables `promptvars` and prepends one hook to `PROMPT_COMMAND`, preserving
  existing commands (including arrays on 5.1+). Bash 5 uses `EPOCHREALTIME`;
  older Bash reports whole seconds. Before 4.4 the timer needs a `DEBUG` trap;
  if another tool owns it, agnost leaves it alone and omits durations.
- Fish replaces `fish_prompt` and clears `fish_right_prompt`. It uses native
  `CMD_DURATION` once per command, not again on an empty Enter.

## Tab completion

Use the corresponding line in your shell configuration, independently of
prompt setup. In Zsh run this **after** `compinit`.

```zsh
source <(agnost completions zsh)
```

```bash
eval "$(agnost completions bash)"
```

```fish
agnost completions fish | source
```

Try `agnost init `, `agnost preview --theme ` or `agnost render --config `
followed by Tab. The generated scripts are standalone; if you save one to
a file, regenerate it after upgrades. Generation doesn't read your config.

## Zsh refresh modes

The default **two-phase prompt** makes the input line available without
waiting for Git status or tool versions. The first frame reads HEAD and cached
predictions. Only a visible Git segment or an uncached installed project tool
requests a background Full render. Otherwise the hook runs just one `agnost`
process. When the Full frame differs, ZLE redraws in place without changing
the editing buffer or cursor. Both frames use the same exit code, job count,
width and command duration.

| `agnost init zsh` option | Behavior |
| --- | --- |
| No flag | Fast, then conditional Full in interactive ZLE. Without ZLE or `zsh/system`, wait for Full. |
| `--sync` | Wait for one Full render; no background refresh. |
| `--fast` | One snapshot-only render; never probe Git or project tools. |

The two flags are mutually exclusive and override top-level `sync = true`
(default `false`). Re-run `eval "$(agnost init zsh)"` after changing `sync`.
Standalone `agnost render` still defaults to Full.

`agnost init zsh --transient` or `transient = true` folds submitted lines to
`❯ command` with the original prompt's success/error color. Even with folding
off, submitting the line disconnects its refresh so a late result cannot
overwrite a newer prompt. ZLE starts **no subprocess on submission** and
leaves `accept-line` and signal handlers alone. Re-running init replaces
agnost's hooks.

## Optional config file

No file is required. To get started without overwriting an existing config:

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/agnost"
mkdir -p "$dir"
test -e "$dir/config.toml" || agnost config default > "$dir/config.toml"
agnost config check
```

`render`, `init`, `preview`, `doctor` and `config check` look for
`--config PATH`, then nonempty `$AGNOST_CONFIG`, then
`${XDG_CONFIG_HOME:-$HOME/.config}/agnost/config.toml`. Only a missing
implicit file is ignored, except when creating a file in the interactive
studio. `config check` prints the active source and
settings; `config default` ignores the current configuration entirely.

Explicit flags take precedence over `AGNOST_THEME` and `AGNOST_ASCII=1`,
then the file, then built-ins. All hooks forward only explicit overrides; a relative
`--config` path is anchored at init time. **Edit the file and press Enter** to
reload render settings, including history folding and colors. If validation fails, the hook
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
  its worker and commands entirely. Keep `"toolchain"` in the list to use
  project versions (off by default).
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

## Interactive theme studio

```sh
agnost preview -i
agnost preview --interactive --theme catppuccin-latte --separator round
agnost preview -i --config ./try-agnost.toml --cols 80
```

Both stdin and stdout must be terminals. Compare the current workspace with
a clean day-to-day prompt, a dirty branch with a 3.4s command and optional
polyglot versions, and a remote exit 127. Resize the terminal to see the
same folding as `render`; `--cols` pins the preview width. Without `-i`,
`preview` still prints a static, pipe-friendly gallery without probing your project.

| Terminal background | Themes |
| --- | --- |
| Dark | `polish-dark` (default), `nord`, `catppuccin` (Mocha), `solarized`, `tokyo-night`, `gruvbox` |
| Light | `catppuccin-latte`, `solarized-light` |

All eight support TrueColor and ANSI 256. `catppuccin-mocha`, `solarized-dark`
and `gruvbox-dark` are accepted aliases. Saving writes the canonical names.
The badge describes the intended background; it does not change your terminal.

| Keys | Action |
| --- | --- |
| ↑ / ↓ or `k` / `j` | Previous / next theme, wrapping at either end |
| ← / → or `h` / `l`, Tab | Cycle `auto`, `sharp`, `round`, `ascii` |
| `m` / `t` | Toggle one/two lines / transient history |
| `v` / `b` / `c` | Toggle project versions / Conda base / clock |
| `p` | Toggle loaded `[palette]` overrides. **Saving while off removes them.** |
| `r` | Reset to the opening settings, including environment and CLI overrides |
| Enter or `s` | Save and exit |
| `q`, Esc or Ctrl-C | Exit without saving |

The studio takes one snapshot on startup. To make `v` instantaneous it probes
detected project tools **even when initially hidden** if `toolchain` is in
`segments`. Use a trusted `PATH`; set `[toolchains] timeout_ms = 0` to prevent
version probes. No key or resize launches a subprocess. The live preview
respects omitted segments, detection order, directory rules and time thresholds.

Save writes the effective settings to the config path shown at the bottom,
creating missing directories and atomically replacing a regular file. Symlink
targets are refused. Settings outside the studio are retained, but the TOML is
regenerated, not edited in place: custom comments and formatting are not kept.
Each shell reads the file on the next prompt; environment and init flags still take
precedence. Use `agnost config check` to inspect the result.

## Customize

All three `agnost init` targets and `agnost render` share these options:

| Option | Values and defaults |
| --- | --- |
| `--config` | Explicit path to a config file. |
| `--theme` | Any of the [eight themes](#interactive-theme-studio). A valid `AGNOST_THEME` supplies the default. |
| `--separator` | `auto` chooses `sharp` (``), or `ascii` (`>`) for `TERM=linux`, `TERM=dumb` or `AGNOST_ASCII=1`. Choose `round` for `…`. |
| `--color-mode` | `auto` uses `truecolor` for `COLORTERM` containing `truecolor` or `24bit`, otherwise `ansi256`. Both can be forced. |
| `--single-line` | Put input after the segments, without a right column. |
| `--no-conda-base` | Hide Conda `base`. By default the prompt includes Conda and Python venv names. |
| `--no-time` | Hide the clock but keep slow-command durations. |
| `--threshold-ms` | Show durations at or above this value (default `2000`). |
| `--fast` | Read metadata and cached predictions only. No Git or tool subprocesses or background refresh. |
| `--toolchains` / `--no-toolchains` | Enable or disable project versions; also available in `preview` with fixed examples. |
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
- `render` writes **no final newline**. `--shell raw` and `--shell fish` emit
  terminal ANSI. `--shell bash` adds Readline nonprinting markers; the default
  `--shell zsh` marks nonprinting spans and doubles literal `%`.
  `render --transient` emits only the chevron without any collection.
  **Never evaluate `render` output or assign it directly to `PS1`.** The
  generated hooks use fixed references (`PROMPT='${_AGNOST_PROMPT}'` and
  `PS1='$_AGNOST_PS1'`) or write directly to Fish, keeping names out of shell code.
- `doctor` reports the binary, configured Zsh init default, terminal settings, UTF-8 locale hint, glyph
  strip, integration variables, Git paths and cache location/security. It times
  **in-process** `collect + render` for Full then Fast in the current directory
  (one warmup and ten runs each).

## Git behavior

Set `AGNOST_GIT_BIN` to a trusted executable path **before** init to override
Git. Otherwise init resolves Git on `PATH` once, keeping custom/Homebrew Git.
For `/usr/bin/git` on macOS it tries Command Line Tools, Xcode, then `xcrun
--find git` to avoid the developer tools launcher. Standalone `render` uses
`AGNOST_GIT_BIN` if nonempty, otherwise `git` on `PATH`.

One worker reads Git metadata directly and runs `git --no-optional-locks
status --porcelain=v2 --branch`. Detached HEAD exact-tag lookup shares the
same deadline. On status failure or timeout the ref and operation remain,
but **absence of change marks does not certify a clean tree**. The timeout
is not a hard bound on filesystem access, spawning, scheduling or reaping.

## Fast predictions and project versions

Default `render` (Full) updates the Git snapshot only after successful status.
`render --fast` runs **zero subprocesses**. It reads the branch, commit and
operation directly, reusing marks and tags only for a matching ref and commit.
Edits without a commit can leave those predictions stale. `init zsh --fast` is
snapshot-only, not an async refresh loop; use normal init for live status.

For integrations, `render --fast --with-refresh-hint` writes `1` and a newline
before the prompt when Git is visible or an installed project tool needs a
version probe. Otherwise it writes `0` and a newline. Run Full with the same
shell state on `1`. Full itself always reports `0`.

To opt in, set `enabled = true` in the template's `[toolchains]` table
and keep `"toolchain"` in `segments`, or use `agnost init zsh --toolchains`
with the default segments.

```toml
[toolchains]
enabled = true
detect = ["rust", "node", "go"]
timeout_ms = 100  # shared across all missing versions; 0 disables probes
```

Markers are checked from the current directory up to and including the first
worktree root, home or filesystem root. Rust uses `Cargo.toml`, `rust-toolchain`
or `rust-toolchain.toml`; Node uses `package.json`, `.nvmrc` or `.node-version`;
Go uses `go.mod` or `go.work`. Full runs `rustc --version`, `node -v` or
`go version` on cache misses only. Use a trusted `PATH`. Missing executables
are skipped. Output follows `detect` order, e.g. `rs 1.99 · node 22.11 · go 1.24`.
Binary metadata, version pins (including asdf/mise) and manager environment
overrides participate in the cache key.

Cache discovery: nonempty `AGNOST_CACHE_DIR`, then `$XDG_CACHE_HOME/agnost`,
then `${TMPDIR:-/tmp}/agnost-<euid>`. Choose a dedicated directory **outside**
your worktree. New directories and entries use `0700` and `0600`. Symlinked,
foreign-owned or group/world-writable directories disable caching silently.
Snapshots contain data, not rendered text, so palette and separator edits
apply immediately on hits.

## Release latency

Measured on macOS 26.6 arm64, Rust 1.99.1, with disposable Git fixtures.
Each CLI sample launches `agnost render --shell zsh --zsh-frame --cols 120 --duration-ms 3400`
(with `--fast --with-refresh-hint` for Fast) and captures output through process exit. This includes
startup and argument parsing, not Zsh startup or repaint. Toolchains are off.
Full runs first to populate snapshots. Three warmups, then 100 samples per
row; times below are P50 / P95 in milliseconds.

| CLI working directory / Git | Fast | Full |
| --- | ---: | ---: |
| Outside Git | 1.490 / 1.587 | 1.518 / 2.015 |
| Clean, 1 file / init-selected Command Line Tools | 1.570 / 1.663 | 5.532 / 6.005 |
| Dirty, 1 file / init-selected Command Line Tools | 1.564 / 1.657 | 5.652 / 6.142 |
| Dirty, 1 file / PATH `/usr/bin/git` | 1.569 / 1.662 | 11.704 / 12.748 |
| Dirty, 5,000 tracked files / init-selected Command Line Tools | 1.583 / 1.778 | 84.056 / 85.680 |

In-process (`CollectInput::from_process` + collect + render, PATH Git),
the one-file dirty fixture measured **0.115 / 0.124 ms Fast** versus
**9.673 / 10.189 ms Full**. These are local measurements, not upper bounds
for large repositories or slow filesystems.

## Verify and reproduce

Tests need Git, `/bin/bash` and Zsh (tested with 5.9, including `zsh/zpty`,
`zsh/zselect`, `zsh/datetime`, `zsh/system` and ZLE). A distinct `bash` on
`PATH` is also exercised. Install `fish` on `PATH` to run live Fish checks in
addition to script assertions. Tests use disposable repositories and private
shell configuration. No remote service is needed.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# Bash PTY, injection, Fish and live completions:
cargo test --test cli shells::
# Just the interactive studio's real PTY tests:
cargo test --test cli preview::pty_
cargo build --release --locked
# Process-inclusive table above:
cargo test --release --test cli end_to_end_latency -- --ignored --nocapture
# Library only, including a deliberately hanging Git:
cargo test --release --test collect latency -- --ignored --nocapture
```

See [architecture](ARCHITECTURE.md), the [library example](src/lib.rs), and
the [legacy pure-Zsh theme](legacy/agnoster-polish.zsh-theme).

## License

[MIT](LICENSE) · [Changelog](CHANGELOG.md)
