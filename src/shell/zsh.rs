use super::Invocation;

pub(super) fn init(Invocation { executable, flags }: Invocation, async_enabled: bool) -> String {
    let async_enabled = u8::from(async_enabled);
    format!(
        r#"export CONDA_CHANGEPS1=false
export VIRTUAL_ENV_DISABLE_PROMPT=1
setopt prompt_subst prompt_percent
zmodload zsh/datetime 2>/dev/null || :
autoload -Uz add-zsh-hook

{git}
{async_hooks}
typeset -gi _AGNOST_ASYNC_ENABLED=0
typeset -g _AGNOST_CMD_START=''
_agnost_preexec() {{
  _AGNOST_CMD_START=${{EPOCHREALTIME:-}}
}}
_agnost_precmd() {{
  local exit_code=$?
  emulate -L zsh
  _agnost_async_cancel
  _AGNOST_LINE_FINISHED=0
  (( ++_AGNOST_GEN ))
  local -a duration args first
  if [[ -n $_AGNOST_CMD_START ]]; then
    integer elapsed_ms=$(( (EPOCHREALTIME - _AGNOST_CMD_START) * 1000 ))
    _AGNOST_CMD_START=''
    (( elapsed_ms >= 0 )) && duration=(--duration-ms $elapsed_ms)
  fi
  local jobs=${{(%):-%j}} cols=$(( COLUMNS > 0 ? COLUMNS : 80 ))
  args=(render --shell zsh --zsh-frame{flags} \
    --exit-code "$exit_code" --jobs "$jobs" --cols "$cols" "${{duration[@]}}")
  if (( _AGNOST_ASYNC_ENABLED )) && [[ -o interactive && -o zle ]]; then
    first=(--fast --with-refresh-hint)
  fi
  local frame hint=0 fd
  if ! frame="$(command {executable} "${{args[@]}}" "${{first[@]}}")"; then
    frame=$'\n> '
  elif (( $#first )); then
    hint=${{frame%%$'\n'*}}
    frame=${{frame#*$'\n'}}
  fi
  typeset -g _AGNOST_TRANSIENT="${{frame%%$'\n'*}}"
  typeset -g _AGNOST_PROMPT="${{frame#*$'\n'}}"
  PROMPT='${{_AGNOST_PROMPT}}'
  RPROMPT=''
  if [[ $hint == 1 && -o interactive && -o zle ]]; then
    exec {{fd}}< <(command {executable} "${{args[@]}}" 2>/dev/null) || return 0
    _AGNOST_ASYNC_FD=$fd
    _AGNOST_ASYNC_GEN=$_AGNOST_GEN
    zle -F "$fd" _agnost_async_cb 2>/dev/null || _agnost_async_cancel
  fi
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
    [[ $CONTEXT == start ]] || return 0
    _AGNOST_LINE_FINISHED=1
    _agnost_async_cancel
    [[ -n ${{_AGNOST_TRANSIENT:-}} ]] || return 0
    PROMPT=$_AGNOST_TRANSIENT
    zle .reset-prompt
  }}
  if add-zle-hook-widget line-finish _agnost_line_finish && (( {async_enabled} )) && zmodload zsh/system 2>/dev/null; then
    _AGNOST_ASYNC_ENABLED=1
  fi
fi
"#,
        async_hooks = include_str!("async.zsh"),
        git = super::git_setup("whence -p"),
    )
}
