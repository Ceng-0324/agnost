use super::Invocation;

pub(super) fn init(Invocation { executable, flags }: Invocation) -> String {
    format!(
        r#"set -gx CONDA_CHANGEPS1 false
set -gx VIRTUAL_ENV_DISABLE_PROMPT 1
if not test -n "$AGNOST_GIT_BIN"
    set -l git_bin (command -s git)
    if test "$git_bin" = /usr/bin/git; and test (uname -s) = Darwin
        if test -x {clt}
            set git_bin {clt}
        else if test -x {xcode}
            set git_bin {xcode}
        else
            set git_bin (/usr/bin/xcrun --find git 2>/dev/null)
            test -x "$git_bin"; or set git_bin git
        end
    end
    test -n "$git_bin"; or set git_bin git
    set -gx AGNOST_GIT_BIN "$git_bin"
else
    set -gx AGNOST_GIT_BIN "$AGNOST_GIT_BIN"
end

set -e -g _AGNOST_PENDING
function _agnost_preexec --on-event fish_preexec
    set -g _AGNOST_PENDING 1
end

function fish_prompt
    set -l exit_code $status
    set -l raw_duration "$CMD_DURATION"
    set -l duration
    if set -q _AGNOST_PENDING
        set -e -g _AGNOST_PENDING
        if string match -qr '^[0-9]+$' -- "$raw_duration"
            set duration --duration-ms "$raw_duration"
        end
    end
    set -l jobs (count (jobs -p))
    set -l cols 80
    if string match -qr '^[1-9][0-9]*$' -- "$COLUMNS"
        set cols "$COLUMNS"
    end
    command {executable} render --shell fish{flags} \
        --exit-code $exit_code --jobs $jobs --cols "$cols" $duration
    or printf '> '
end

function fish_right_prompt
end
"#,
        clt = crate::CLT_GIT,
        xcode = crate::XCODE_GIT,
    )
}
