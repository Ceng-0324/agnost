# One reader per prompt. Keep the generation monotonic across repeated init.
typeset -gi _AGNOST_GEN _AGNOST_ASYNC_GEN _AGNOST_LINE_FINISHED=1
typeset -g _AGNOST_ASYNC_FD _AGNOST_ASYNC_BUF

_agnost_async_close() {
  local fd=$1
  zle -F "$fd" 2>/dev/null || :
  # Scope stderr redirection to the group, not the user's shell.
  { exec {fd}<&- } 2>/dev/null || :
}

_agnost_async_cancel() {
  emulate -L zsh
  if [[ -n ${_AGNOST_ASYNC_FD:-} ]]; then
    _agnost_async_close "$_AGNOST_ASYNC_FD"
  fi
  _AGNOST_ASYNC_FD=''
  _AGNOST_ASYNC_GEN=0
  _AGNOST_ASYNC_BUF=''
}
_agnost_async_cancel

_agnost_async_cb() {
  emulate -L zsh
  if [[ -z $_AGNOST_ASYNC_FD || $1 != $_AGNOST_ASYNC_FD ]]; then
    _agnost_async_close "$1"
    return 0
  fi

  # One nonblocking byte read per wakeup, including on HUP: the last
  # write can still be buffered. Never split on newlines or UTF-8 boundaries.
  local chunk
  if sysread -i "$1" -t 0 -s 8192 chunk; then
    _AGNOST_ASYNC_BUF+=$chunk
    return 0
  else
    case $? in
      4) return 0 ;;  # not ready
      5) ;;           # EOF
      *) _agnost_async_cancel; return 0 ;;
    esac
  fi

  local gen=$_AGNOST_ASYNC_GEN frame=$_AGNOST_ASYNC_BUF
  _agnost_async_cancel
  (( gen == _AGNOST_GEN && !_AGNOST_LINE_FINISHED )) || return 0
  # Both layouts end in the input chevron's reset and trailing space.
  [[ $frame == *$'\n'*$'%{\e[0m%} ' ]] || return 0
  local new_prompt=${frame#*$'\n'}
  _AGNOST_TRANSIENT=${frame%%$'\n'*}
  if [[ $new_prompt != "$_AGNOST_PROMPT" ]]; then
    _AGNOST_PROMPT=$new_prompt
    PROMPT='${_AGNOST_PROMPT}'
    zle && zle .reset-prompt
  fi
  return 0
}
