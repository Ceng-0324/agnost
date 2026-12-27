export ZDOTDIR=$HOME
source "${0:h}/pty-driver.zsh" zsh -di
until_visible $'\e[?2004h'
# Complete unique prefixes in the actual ZLE buffer and submit to a stub.
for pair in 'init ba: init bash' 'render --theme tok: render --theme tokyo-night' \
            'preview --theme catppuccin-l: preview --theme catppuccin-latte' \
            'config ch: config check' 'render --config confi: render --config config.toml'; do
  screen=''
  zpty -wn session "agnost ${pair%%:*}"$'\t\r'
  until_visible "args:${pair#*:}"
  until_visible $'\e[?2004h'
done
