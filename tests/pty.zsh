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
until_visible() {
  local chunk
  local -F deadline=$(( EPOCHREALTIME + 6 ))
  while [[ $screen != *"$1"* ]]; do
    (( EPOCHREALTIME < deadline && ${#screen} < 65536 )) || fail 'ZLE loop'
    zselect -t 50 -r $fd || continue
    zpty -r session chunk || fail 'Zsh stopped'
    screen+=$chunk
  done
}

frame() {
  screen=''
  until_visible $'\e[?2004h'
  [[ $screen == *'╭─'*'╰─'* ]] || fail 'missing full prompt'
  [[ -z ${CASE:-} ]] || return 0
  [[ $screen == *'$(echo PWNED) `touch MARK` $HOME 100%'* ]] || fail 'expanded prompt data'
  [[ ! -e MARK ]] || fail 'command ran'
}

ok=$'\e[38;5;78m❯\e[0m '
err=$'\e[38;5;203m❯\e[0m '
frame

# Wait for a real completion, not a guessed delay before the next command.
completed() {
  local -F deadline=$(( EPOCHREALTIME + 6 ))
  while [[ ! -f done || $(<done) != *$1 ]]; do
    (( EPOCHREALTIME < deadline )) || fail "no EOF for generation $1"
    sleep 0.01
  done
}

reaped() {
  local entry
  local -F deadline=$(( EPOCHREALTIME + 6 ))
  for entry in ${(f)"$(<calls)"}; do
    while kill -0 "${entry%% *}" 2>/dev/null; do
      (( EPOCHREALTIME < deadline )) || fail "unreaped $entry"
      sleep 0.01
    done
  done
}

case ${CASE:-} in
  typing)
    zpty -w session 'cd repo; print -r -- $EPOCHREALTIME > ../start'
    frame
    elapsed=$(( EPOCHREALTIME - $(<start) ))
    [[ $screen == *' main'* && $screen != *±* ]] || fail 'missing cold HEAD'
    (( elapsed < 0.20 )) || fail "blocked first frame: $elapsed"
    # Leave the cursor BEFORE the final d, then insert a letter after repaint.
    zpty -wn session $'print -r -- typd\002'
    screen=''
    until_visible 'main ±'
    (( EPOCHREALTIME - $(<start) >= 0.24 )) || fail 'Git was not deferred'
    zpty -wn session $'e\005 > ../executed\r'
    frame
    [[ -f executed && $(<executed) == typed ]] || fail 'editing buffer or cursor changed'
    [[ $screen == *'main ±'* ]] || fail 'missing warm first frame'
    completed 3
    reaped
    ! zselect -t 10 -r $fd || fail 'identical Full frame redrew'
    exit 0 ;;
  race)
    zpty -w session 'cd repo'
    frame
    [[ $screen == *' main'* && $screen != *±* ]] || fail 'not cold'
    deadline=$(( EPOCHREALTIME + 3 ))
    while [[ ! -e git-calls ]]; do
      (( EPOCHREALTIME < deadline )) || fail 'Git never started'
      sleep 0.01
    done
    zpty -w session 'cd ..'
    frame
    [[ $screen == *'m~ '* && $screen != *main* ]] || fail 'wrong directory'
    reaped
    [[ ! -e done && $(<audit) != *':0:'* ]] || fail 'callback survived line-finish'
    ! zselect -t 10 -r $fd || fail 'late repaint'
    exit 0 ;;
  duration)
    zpty -w session 'cd repo; (sleep 0.1; exit 42)'
    frame
    [[ $screen == *'✘ 42'*'main'*'0.1s'*$err* && $screen != *±* ]] || fail 'Fast state'
    screen=''
    until_visible 'main ±'
    until_visible '0.1s'
    [[ $screen == *'✘ 42'*'main ±'*'0.1s'* ]] || fail 'Full state'
    completed 2
    calls=( "${(@f)$(<calls)}" )
    [[ $#calls == 3 && ${calls[2]#* } == "${calls[3]#* } --fast --with-refresh-hint" ]] ||
      fail "shell state changed between passes: $calls"
    exit 0 ;;
  leaks)
    for gen in {2..4}; do
      zpty -w session 'true'
      frame
      calls=( "${(@f)$(<calls)}" )
      (( $#calls == gen )) || fail 'extra non-repo render'
    done
    for entry in $calls; do
      [[ $entry == *'--fast --with-refresh-hint'* ]] || fail 'non-repo Full'
    done
    zpty -w session 'cd repo'
    frame
    completed 5
    for gen in {6..21}; do
      zpty -w session 'true'
      frame
      completed $gen
    done
    zpty -w session 'cd ..'
    frame
    reaped
    calls=( "${(@f)$(<calls)}" )
    (( $#calls == 4 + 2 * 17 + 1 )) || fail "wrong render count: $#calls"
    counts=( "${(@f)$(<audit)}" )
    [[ $#counts == 21 && $counts[1] == <->:1: && ${#${(u)counts}} == 1 ]] || fail "FDs: $counts"
    git_calls=( "${(@f)$(<git-calls)}" )
    (( $#git_calls == 17 )) || fail "wrong Git count: $#git_calls"
    exit 0 ;;
  sync)
    zpty -w session 'cd repo; eval "$("$AGNOST" init zsh --sync --git-timeout-ms 3000)"'
    frame
    [[ $screen == *'main ±'* ]] || fail '--sync did not wait'
    zpty -w session 'print sync=true > ../settings; export AGNOST_CONFIG=$HOME/settings; eval "$("$AGNOST" init zsh --git-timeout-ms 3000)"; print hello > file'
    frame
    [[ $screen == *' main'* && $screen != *±* && $(<git-calls) == *$'\n'* ]] || fail 'sync config'
    zpty -w session 'eval "$("$AGNOST" init zsh --fast)"; print dirty > file'
    frame
    [[ $screen == *' main'* && $screen != *±* ]] || fail 'explicit Fast'
    git_calls=( "${(@f)$(<git-calls)}" )
    (( $#git_calls == 2 )) || fail 'unexpected Full'
    exit 0 ;;
esac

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
