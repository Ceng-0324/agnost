export TERM=dumb
source "${0:h}/pty-driver.zsh" "$FISH_BIN" -N -i -C 'set -g fish_greeting; source init.fish; source init.fish; cd repo'

screen=''
until_visible $'❯\e[0m '
[[ $screen != *'✘'* && $screen != *'m'<->'.'<->'s'* ]] || fail 'initial fish prompt'

screen=''
zpty -w session 'command sleep 0.25; false'
until_visible $'❯\e[0m '
[[ $screen == *'✘ 1'*'m'<->'.'<->'s'* ]] || fail 'fish exit or duration'

screen=''
zpty -wn session $'\r'
until_visible $'❯\e[0m '
[[ $screen != *'m'<->'.'<->'s'* ]] || fail 'fish empty Enter reused duration'

zpty -w session 'exit'
