use std::{env, io};

use agnost::{config::ShellTarget, render::render_transient};
use clap::ValueEnum;

use crate::Prompt;

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn name(value: impl ValueEnum) -> String {
    value.to_possible_value().unwrap().get_name().to_owned()
}

pub fn init(prompt: &Prompt) -> io::Result<String> {
    let exe = env::current_exe()?;
    let executable = quote(exe.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "agnost's path must be UTF-8 for Zsh integration",
        )
    })?);
    // Only clap-enumerated names, integers and fixed switches enter shell source.
    let mut flags = format!(
        "--theme {} --separator {} --color-mode {} --threshold-ms {} --git-timeout-ms {}",
        prompt.theme,
        name(prompt.terminal.separator),
        name(prompt.terminal.color_mode),
        prompt.threshold_ms,
        prompt.git_timeout_ms,
    );
    for (enabled, flag) in [
        (prompt.single_line, " --single-line"),
        (prompt.no_conda_base, " --no-conda-base"),
        (prompt.no_time, " --no-time"),
    ] {
        if enabled {
            flags.push_str(flag);
        }
    }
    let mut script = format!(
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
  typeset -g _AGNOST_LAST_EXIT=$exit_code
  typeset -g _AGNOST_PROMPT=''
  _AGNOST_PROMPT="$(command {executable} render --shell zsh {flags} \
    --exit-code "$exit_code" --jobs "$jobs" --cols "$(( COLUMNS > 0 ? COLUMNS : 80 ))" "${{duration[@]}}")" || _AGNOST_PROMPT='> '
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
"#,
        clt = crate::CLT_GIT,
        xcode = crate::XCODE_GIT
    );
    if prompt.transient {
        let opts = prompt.options(ShellTarget::Zsh);
        script.push_str(&format!(
            r#"typeset -g _AGNOST_TRANSIENT_OK={ok}
typeset -g _AGNOST_TRANSIENT_ERR={err}
if [[ -o interactive && -o zle ]] && zmodload zsh/zle; then
  autoload -Uz add-zle-hook-widget
  _agnost_line_finish() {{
    [[ $CONTEXT == start ]] || return 0
    if (( _AGNOST_LAST_EXIT == 0 )); then
      PROMPT=$_AGNOST_TRANSIENT_OK
    else
      PROMPT=$_AGNOST_TRANSIENT_ERR
    fi
    zle .reset-prompt
  }}
  add-zle-hook-widget line-finish _agnost_line_finish
fi
"#,
            ok = quote(&render_transient(true, &opts)),
            err = quote(&render_transient(false, &opts))
        ));
    }
    Ok(script)
}
