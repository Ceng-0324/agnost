# PS0 expands once per command, not on blank lines. A zero-length slice
# records the start in the parent shell without printing or forking.
if (( BASH_VERSINFO[0] >= 5 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4) )); then
  _AGNOST_EMPTY=''
  if [[ -n ${EPOCHREALTIME:-} ]]; then
    _AGNOST_TIMER='${_AGNOST_EMPTY:0:$((_AGNOST_CMD_START=10#${EPOCHREALTIME//[!0-9]/}/1000,0))}'
  else
    _AGNOST_TIMER='${_AGNOST_EMPTY:0:$((_AGNOST_CMD_START=SECONDS*1000,0))}'
  fi
  [[ ${PS0:-} == *"$_AGNOST_TIMER"* ]] || PS0=${PS0:-}$_AGNOST_TIMER
elif [[ -z $(trap -p DEBUG) ]]; then
  # Legacy Bash has no PS0. Arm only after the user's prompt hooks finish.
  _AGNOST_ARMED=0
  _agnost_preexec() {
    if [[ $_AGNOST_ARMED == 1 ]]; then
      _AGNOST_ARMED=0
      if [[ $BASH_COMMAND != _agnost_prompt_cmd ]]; then
        _AGNOST_CMD_START=$((SECONDS * 1000))
      fi
    fi
  }
  trap '_agnost_preexec' DEBUG
fi

# Let Bash run existing hooks in their original scope, with the saved status.
if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == 'declare -a '* ]] &&
   (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
  if [[ ${PROMPT_COMMAND[0]:-} != _agnost_prompt_cmd ]]; then
    PROMPT_COMMAND=(_agnost_prompt_cmd "${PROMPT_COMMAND[@]}")
  fi
elif [[ ${PROMPT_COMMAND:-} != _agnost_prompt_cmd && ${PROMPT_COMMAND:-} != _agnost_prompt_cmd$'\n'* ]]; then
  PROMPT_COMMAND=_agnost_prompt_cmd${PROMPT_COMMAND:+$'\n'"$PROMPT_COMMAND"}
  if [[ -n ${_AGNOST_ARMED:-} ]]; then
    PROMPT_COMMAND+=$'\n_AGNOST_ARMED=1'
  fi
fi
