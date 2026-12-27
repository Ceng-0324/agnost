use super::Invocation;

pub(super) fn init(Invocation { executable, flags }: Invocation) -> String {
    format!(
        r#"export CONDA_CHANGEPS1=false
export VIRTUAL_ENV_DISABLE_PROMPT=1
{git}

# PS1 is always a fixed reference. Never reparse a path or ref as prompt code.
shopt -s promptvars
_AGNOST_CMD_START=''
_agnost_prompt_cmd() {{
  local exit_code=$?
  local now elapsed
  local -a pids
  set --
  if [[ -n $_AGNOST_CMD_START ]]; then
    if [[ -n ${{EPOCHREALTIME:-}} ]]; then
      now=$((10#${{EPOCHREALTIME//[!0-9]/}} / 1000))
    else
      now=$((SECONDS * 1000))
    fi
    elapsed=$((now - _AGNOST_CMD_START))
    _AGNOST_CMD_START=''
    (( elapsed < 0 )) || set -- --duration-ms "$elapsed"
  fi
  pids=( $(jobs -p) )
  _AGNOST_PS1=$(command {executable} render --shell bash{flags} \
    --exit-code "$exit_code" --jobs "${{#pids[@]}}" --cols "${{COLUMNS:-80}}" "$@") || _AGNOST_PS1='> '
  PS1='$_AGNOST_PS1'
  return "$exit_code"
}}

{hooks}"#,
        git = super::git_setup("type -P"),
        hooks = include_str!("hooks.bash"),
    )
}
