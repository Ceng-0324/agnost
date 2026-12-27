source "${0:h}/pty-driver.zsh" "$BASH_BIN" --noprofile --rcfile "$HOME/test bashrc" -i

frame() {
  screen=''
  # Readline can repaint the old input line before executing the command.
  until_visible 'tail-hook'
  local submitted=${screen%%tail-hook*}
  screen=${screen#*tail-hook}
  until_visible $'❯\e[0m '
  screen=$submitted$screen
  [[ $screen == *'hook:'* && $screen != *'hook:'*'hook:'* ]] || fail 'lost or duplicated hook'
  [[ $screen == *"$DIR_LITERAL"*"$REF_LITERAL"* && $screen == *'$(touch ENV)'* ]] || fail 'prompt data expanded'
  [[ $screen != *$'\x01'* && $screen != *$'\x02'* ]] || fail 'Readline markers leaked'
}
frame
[[ $screen != *'✘'* && $screen != *'s'$'\e[0m'* ]] || fail 'initial prompt'
zpty -w session 'sleep 1.1; agnost_nonexistent_command'
frame
[[ $screen == *'hook:127'*'✘ 127'*'m'<->'.'<->'s'* ]] || fail 'exit or duration'
zpty -wn session $'\r'
frame
[[ $screen != *'m'<->'.'<->'s'* ]] || fail 'empty Enter reused duration'
zpty -w session 'true'
frame
[[ $screen == *'hook:0'* && $screen != *'✘'* ]] || fail 'exit recovery'
zpty -w session 'sleep 10 &'
frame
[[ $screen == *'⚙'* ]] || fail 'missing job'
zpty -w session 'kill %1; wait 2>/dev/null; true'
frame
[[ $screen != *'⚙'* ]] || fail 'stale job'
print -r -- 'theme="nord"' > "$HOME/config.toml"
zpty -wn session $'\r'
frame
[[ $screen == *$'\e[48;5;67m'* ]] || fail 'config not reloaded'
zpty -wn session $'agnost init bash --theme tok\t\r'
frame
[[ $screen == *'args: init bash --theme tokyo-night'* ]] || fail 'Readline completion'
