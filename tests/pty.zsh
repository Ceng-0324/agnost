# Drive an interactive Zsh through its own PTY, not print -P. The child reads
# our disposable .zshrc before ZLE has ever seen a command.
zmodload zsh/zpty && zmodload zsh/zselect && zmodload zsh/datetime || exit 1
export ZDOTDIR=$HOME
zpty -b session zsh -di || exit 1
integer fd=$REPLY
trap 'zpty -d session' EXIT

fail() {
  print -ru2 -- "$1; terminal output: ${(qqq)screen}"
  exit 1
}

# Wait for ZLE to enable bracketed paste after each new prompt. Bound both
# silence and output so a recursive widget cannot hang cargo test.
frame() {
  local chunk
  local -F deadline=$(( EPOCHREALTIME + 6 ))
  screen=''
  while [[ $screen != *$'\e[?2004h'* ]]; do
    (( EPOCHREALTIME < deadline && ${#screen} < 65536 )) || fail 'ZLE loop'
    zselect -t 50 -r $fd || continue
    zpty -r session chunk || fail 'Zsh stopped'
    screen+=$chunk
  done
  [[ $screen == *'╭─'*'╰─'* ]] || fail 'missing full prompt'
  [[ $screen == *'$(echo PWNED) `touch MARK` $HOME 100%'* ]] || fail 'expanded prompt data'
  [[ ! -e MARK ]] || fail 'command ran'
}

ok=$'\e[38;5;78m❯\e[0m '
err=$'\e[38;5;203m❯\e[0m '
frame
[[ $screen == *$ok* ]] || fail 'first prompt'
zpty -w session '(exit 127)'
frame
[[ $screen == *"${ok}(exit 127)"*'✘ 127'*$err* ]] || fail 'submission or exit code'
zpty -w session 'true'
frame
[[ $screen == *"${err}true"*'╭─'*$ok* ]] || fail 'error history or recovery'
[[ $(<finish-count) == xx ]] || fail 'custom line-finish widget lost or duplicated'
zpty -w session 'sleep 0.2'
frame
[[ $screen == *'╭─'*'m'<->'.'<->'s'* ]] || fail 'missing command duration'
zpty -wn session $'\r'
frame
[[ $screen != *'╭─'*'m'<->'.'<->'s'* ]] || fail 'duration leaked onto empty line'
zpty -w session 'eval "$("$AGNOST" init zsh --no-time)"'
frame
zpty -w session 'true'
frame
[[ $screen != *"${ok}true"* ]] || fail 'transient hook survived default init'
[[ $(<finish-count) == xxxxxx ]] || fail 'custom widget lost after reload'
