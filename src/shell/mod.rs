mod bash;
mod fish;
mod zsh;

use crate::{InitOptions, Shell};
use clap::ValueEnum;
use std::{env, fmt::Write, io, path::Path};

struct Invocation {
    executable: String,
    flags: String,
}

fn name(value: impl ValueEnum) -> String {
    value.to_possible_value().unwrap().get_name().to_owned()
}

pub fn init(shell: Shell, config: Option<&Path>, sync_default: bool) -> io::Result<String> {
    let InitOptions { prompt, fast } = match &shell {
        Shell::Zsh { options, .. } | Shell::Bash(options) | Shell::Fish(options) => options,
    };
    let quote = |path: &Path| -> io::Result<String> {
        let value = path.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "shell integration paths must be UTF-8",
            )
        })?;
        let literal = match shell {
            Shell::Fish(_) => value.replace('\\', "\\\\").replace('\'', "\\'"),
            _ => value.replace('\'', "'\\''"),
        };
        Ok(format!("'{literal}'"))
    };
    let executable = quote(&env::current_exe()?)?;
    // Only explicit overrides are frozen. Anchor paths across cd without resolving symlinks.
    let mut flags = String::new();
    if let Some(path) = config {
        write!(flags, " --config {}", quote(&std::path::absolute(path)?)?).unwrap();
    }
    for (flag, value) in [
        ("theme", prompt.theme.map(name)),
        ("separator", prompt.separator.map(name)),
        ("color-mode", prompt.color_mode.map(name)),
        ("threshold-ms", prompt.threshold_ms.map(|n| n.to_string())),
        (
            "git-timeout-ms",
            prompt.git_timeout_ms.map(|n| n.to_string()),
        ),
    ] {
        if let Some(value) = value {
            write!(flags, " --{flag} {value}").unwrap();
        }
    }
    for (enabled, flag) in [
        (*fast, " --fast"),
        (prompt.toolchains, " --toolchains"),
        (prompt.no_toolchains, " --no-toolchains"),
        (
            prompt.transient && matches!(shell, Shell::Zsh { .. }),
            " --transient",
        ),
        (prompt.single_line, " --single-line"),
        (prompt.no_conda_base, " --no-conda-base"),
        (prompt.no_time, " --no-time"),
    ] {
        if enabled {
            flags.push_str(flag);
        }
    }
    let invocation = Invocation { executable, flags };
    Ok(match shell {
        Shell::Zsh { sync, .. } => zsh::init(invocation, !sync && !sync_default && !fast),
        Shell::Bash(_) => bash::init(invocation),
        Shell::Fish(_) => fish::init(invocation),
    })
}

// Bash and Zsh share the developer-tools launcher bypass.
fn git_setup(lookup: &str) -> String {
    format!(
        r#"if [[ -z ${{AGNOST_GIT_BIN:-}} ]]; then
  _agnost_resolve_git() {{
    local git_bin
    git_bin=$({lookup} git) || git_bin=''
    if [[ $OSTYPE == darwin* && $git_bin == /usr/bin/git ]]; then
      if [[ -x {clt} ]]; then
        git_bin={clt}
      elif [[ -x {xcode} ]]; then
        git_bin={xcode}
      else
        git_bin=$(/usr/bin/xcrun --find git 2>/dev/null) || git_bin=''
        [[ -x $git_bin ]] || git_bin=''
      fi
    fi
    export AGNOST_GIT_BIN="${{git_bin:-git}}"
  }}
  _agnost_resolve_git
  unset -f _agnost_resolve_git
else
  export AGNOST_GIT_BIN
fi"#,
        clt = crate::CLT_GIT,
        xcode = crate::XCODE_GIT
    )
}
