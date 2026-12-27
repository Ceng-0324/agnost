export TERM=dumb
source "${0:h}/pty-driver.zsh" "$FISH_BIN" -N -i -C 'set -g fish_greeting; source init.fish; source init.fish; cd repo; echo FISH_READY'

screen=''
until_visible 'FISH_READY'
screen=${screen#*FISH_READY}
until_visible $'❯\e[0m '
[[ $screen != *'✘'* && $screen != *'m'<->'.'<->'s'* ]] || fail 'initial fish prompt'

screen=''
zpty -w session 'begin; echo FISH_SLOW; command sleep 0.25; false; end'
until_visible 'FISH_SLOW'
screen=${screen#*FISH_SLOW}
until_visible $'❯\e[0m '
[[ $screen == *'✘ 1'*'m'<->'.'<->'s'* ]] || fail 'fish exit or duration'

screen=''
zpty -wn session $'\r'
until_visible $'❯\e[0m '
[[ $screen != *'m'<->'.'<->'s'* ]] || fail 'fish empty Enter reused duration'

zpty -w session 'exit'
