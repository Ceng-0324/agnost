zmodload zsh/zpty && zmodload zsh/zselect && zmodload zsh/datetime || exit 1
# zpty joins its arguments and evaluates them as shell source.
zpty -b session "${(@q)@}" || exit 1
integer fd=$REPLY
trap 'zpty -d session' EXIT

fail() {
  print -ru2 -- "$1; terminal output: ${(qqq)screen}"
  exit 1
}

# Bound both silence and output so a broken prompt cannot hang cargo test.
until_visible() {
  local chunk
  local -F deadline=$(( EPOCHREALTIME + 6 ))
  while [[ $screen != *"$1"* ]]; do
    (( EPOCHREALTIME < deadline && ${#screen} < 65536 )) || fail 'prompt timeout'
    zselect -t 50 -r $fd || continue
    zpty -r session chunk || fail 'shell stopped'
    screen+=$chunk
  done
}
