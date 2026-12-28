export TERM=dumb
source "${0:h}/pty-driver.zsh" "$FISH_BIN" -N -i -C "stty cols 160 rows 24 2>/dev/null; set -gx DEFAULT_USER \"\$USER\"; set -g fish_greeting; source init.fish; source init.fish; cd repo; printf 'FISH_%s\n' READY"

screen=''
until_visible 'FISH_READY'
screen=${screen#*FISH_READY}
until_visible $'❯\e[0m '
[[ $screen != *'✘'* && $screen != *'m'<->'.'<->'s'* ]] || fail 'initial fish prompt'

screen=''
zpty -w session "sh -c 'printf \"FISH_%s\n\" SLOW; sleep 0.25; exit 1'"
until_visible 'FISH_SLOW'
screen=${screen#*FISH_SLOW}
until_visible $'❯\e[0m '
[[ $screen == *'✘ 1'*'m'<->'.'<->'s'* ]] || fail 'fish exit or duration'

screen=''
zpty -wn session $'\r'
until_visible $'❯\e[0m '
[[ $screen != *'m'<->'.'<->'s'* ]] || fail 'fish empty Enter reused duration'

zpty -w session 'exit'
