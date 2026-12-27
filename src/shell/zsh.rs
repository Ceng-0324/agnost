use clap::ValueEnum;
use std::{env, fmt::Write, io, path::Path};

use crate::Prompt;

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn name(value: impl ValueEnum) -> String {
    value.to_possible_value().unwrap().get_name().to_owned()
}

pub fn init(prompt: &Prompt, config: Option<&Path>) -> io::Result<String> {
    let exe = env::current_exe()?;
    let executable = quote(exe.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "agnost's path must be UTF-8 for Zsh integration",
        )
    })?);
    // Do not freeze environment or file settings into the generated hook.
    let mut flags = String::new();
    if let Some(path) = config {
        // Keep relative CLI paths stable across cd, without resolving symlinks.
        let path = std::path::absolute(path)?;
        let path = path.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "config path must be UTF-8 for Zsh integration",
            )
        })?;
        write!(flags, " --config {}", quote(path)).unwrap();
    }
    for (flag, value) in [
        ("theme", prompt.theme.map(name)),
        ("separator", prompt.terminal.separator.map(name)),
        ("color-mode", prompt.terminal.color_mode.map(name)),
        ("threshold-ms", prompt.threshold_ms.map(|n| n.to_string())),
        (
            "git-timeout-ms",
            prompt.git_timeout_ms.map(|n| n.to_string()),
        ),
    ] {
        if let Some(value) = value {
            write!(flags, " --{flag} {value}").unwrap();
        }
    }
    for (enabled, flag) in [
        (prompt.fast, " --fast"),
        (prompt.terminal.toolchains, " --toolchains"),
        (prompt.terminal.no_toolchains, " --no-toolchains"),
        (prompt.transient, " --transient"),
        (prompt.single_line, " --single-line"),
        (prompt.no_conda_base, " --no-conda-base"),
        (prompt.no_time, " --no-time"),
    ] {
        if enabled {
            flags.push_str(flag);
        }
    }
    let script = format!(
        r#"export CONDA_CHANGEPS1=false
export VIRTUAL_ENV_DISABLE_PROMPT=1
setopt prompt_subst prompt_percent
zmodload zsh/datetime 2>/dev/null || :
autoload -Uz add-zsh-hook

if [[ -z ${{AGNOST_GIT_BIN:-}} ]]; then
  () {{
    local git_bin
    git_bin=$(whence -p git) || git_bin=''
    if [[ $OSTYPE == darwin* && $git_bin == /usr/bin/git ]]; then
      if [[ -x {clt} ]]; then
        git_bin={clt}
      elif [[ -x {xcode} ]]; then
        git_bin={xcode}
      else
        git_bin=$(/usr/bin/xcrun --find git 2>/dev/null) || git_bin=''
        [[ -x $git_bin ]] || git_bin=''
      fi
    fi
    typeset -gx AGNOST_GIT_BIN="${{git_bin:-git}}"
  }}
else
  export AGNOST_GIT_BIN
fi

typeset -g _AGNOST_CMD_START=''
_agnost_preexec() {{
  _AGNOST_CMD_START=${{EPOCHREALTIME:-}}
}}
_agnost_precmd() {{
  local exit_code=$?
  emulate -L zsh
  local -a duration
  if [[ -n $_AGNOST_CMD_START ]]; then
    integer elapsed_ms=$(( (EPOCHREALTIME - _AGNOST_CMD_START) * 1000 ))
    _AGNOST_CMD_START=''
    (( elapsed_ms >= 0 )) && duration=(--duration-ms $elapsed_ms)
  fi
  local jobs=${{(%):-%j}}
  local frame
  frame="$(command {executable} render --shell zsh --zsh-frame{flags} \
    --exit-code "$exit_code" --jobs "$jobs" --cols "$(( COLUMNS > 0 ? COLUMNS : 80 ))" "${{duration[@]}}")" || frame=$'\n> '
  typeset -g _AGNOST_TRANSIENT="${{frame%%$'\n'*}}"
  typeset -g _AGNOST_PROMPT="${{frame#*$'\n'}}"
  PROMPT='${{_AGNOST_PROMPT}}'
  RPROMPT=''
}}
add-zsh-hook -D preexec _agnost_preexec
add-zsh-hook -D precmd _agnost_precmd
add-zsh-hook preexec _agnost_preexec
add-zsh-hook precmd _agnost_precmd

if (( $+functions[_agnost_line_finish] )); then
  add-zle-hook-widget -d line-finish _agnost_line_finish
  zle -D _agnost_line_finish
  unfunction _agnost_line_finish
fi
if [[ -o interactive && -o zle ]] && zmodload zsh/zle; then
  autoload -Uz add-zle-hook-widget
  _agnost_line_finish() {{
    [[ $CONTEXT == start && -n ${{_AGNOST_TRANSIENT:-}} ]] || return 0
    PROMPT=$_AGNOST_TRANSIENT
    zle .reset-prompt
  }}
  add-zle-hook-widget line-finish _agnost_line_finish
fi
"#,
        clt = crate::CLT_GIT,
        xcode = crate::XCODE_GIT
    );
    Ok(script)
}
