//! Generate standalone scripts from the built command (including global flags).
use std::{collections::BTreeSet, fmt::Write};

use clap::{Arg, Command, CommandFactory, ValueEnum, ValueHint};

use crate::Cli;

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum CompletionShell {
    Zsh,
    Bash,
    Fish,
}

fn names(arg: &Arg) -> impl Iterator<Item = String> {
    arg.get_long()
        .map(|n| format!("--{n}"))
        .into_iter()
        .chain(arg.get_short().map(|n| format!("-{n}")))
}

fn values(arg: &Arg) -> Vec<String> {
    arg.get_possible_values()
        .into_iter()
        .filter(|v| !v.is_hide_set())
        .map(|v| v.get_name().to_owned())
        .collect()
}

fn visible(cmd: &Command) -> impl Iterator<Item = &Arg> {
    cmd.get_arguments().filter(|a| !a.is_hide_set())
}

// All current options consume either zero or one word. Skip option values
// while resolving the command path, even when a filename looks like a command.
fn visit<'a>(cmd: &'a Command, path: String, nodes: &mut Vec<(String, &'a Command)>) {
    nodes.push((path.clone(), cmd));
    for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set()) {
        visit(sub, format!("{path} {}", sub.get_name()), nodes);
    }
}

pub(crate) fn generate(shell: CompletionShell) -> String {
    let mut root = Cli::command();
    root.build();
    let mut nodes = Vec::new();
    visit(&root, root.get_name().to_owned(), &mut nodes);
    let takes_value = nodes
        .iter()
        .flat_map(|(_, cmd)| visible(cmd))
        .filter(|a| a.get_action().takes_values())
        .flat_map(names)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    match shell {
        CompletionShell::Fish => fish(nodes, &takes_value),
        CompletionShell::Zsh | CompletionShell::Bash => bash_or_zsh(shell, nodes, &takes_value),
    }
}

fn candidates(cmd: &Command) -> Vec<String> {
    let mut words: Vec<_> = cmd
        .get_subcommands()
        .filter(|s| !s.is_hide_set())
        .map(|s| s.get_name().to_owned())
        .collect();
    words.extend(visible(cmd).filter(|a| a.is_positional()).flat_map(values));
    words
}

fn fish(nodes: Vec<(String, &Command)>, takes_value: &[String]) -> String {
    let mut out = format!(
        r#"function __agnost_at
    set -l path agnost
    set -l skip 0
    set -l words (commandline -opc)
    for word in $words[2..-1]
        if test $skip = 1
            set skip 0
            continue
        end
        switch "$word"
            case {options}
                set skip 1
            case '-*'
            case '*'
                set path "$path $word"
        end
    end
    test "$path" = "$argv[1]"
end
complete -c agnost -f
"#,
        options = takes_value.join(" ")
    );
    for (path, cmd) in nodes {
        let candidates = candidates(cmd);
        let base = format!("complete -c agnost -n '__agnost_at \"{path}\"'");
        if !candidates.is_empty() {
            writeln!(out, "{base} -a '{}'", candidates.join(" ")).unwrap();
        }
        for arg in visible(cmd).filter(|a| !a.is_positional()) {
            out.push_str(&base);
            if let Some(n) = arg.get_long() {
                write!(out, " -l {n}").unwrap();
            }
            if let Some(n) = arg.get_short() {
                write!(out, " -s {n}").unwrap();
            }
            if arg.get_action().takes_values() {
                out.push_str(if arg.get_value_hint() == ValueHint::FilePath {
                    " -r -F"
                } else {
                    " -x"
                });
                let choices = values(arg);
                if !choices.is_empty() {
                    write!(out, " -a '{}'", choices.join(" ")).unwrap();
                }
            }
            out.push('\n');
        }
    }
    out
}

fn bash_or_zsh(
    shell: CompletionShell,
    nodes: Vec<(String, &Command)>,
    takes_value: &[String],
) -> String {
    let bash = matches!(shell, CompletionShell::Bash);
    let mut out = if bash {
        String::from(
            r#"_agnost_completions() {
  local ctx=agnost opt='' word i cur="${COMP_WORDS[COMP_CWORD]}" prefix='' choice files=0
  local -a choices=()
  COMPREPLY=()
  for ((i=1; i<COMP_CWORD; i++)); do
    word=${COMP_WORDS[i]}
    # Readline normally splits --option=value at the equals sign.
    if [[ -n $opt && $word == = ]]; then continue; fi
"#,
        )
    } else {
        String::from(
            r#"#compdef agnost
_agnost() {
  local ctx=agnost opt='' word i
  local -a choices
  for ((i=2; i<CURRENT; i++)); do
    word=${words[i]}
"#,
        )
    };
    writeln!(
        out,
        r#"    if [[ -n $opt ]]; then opt=''; continue; fi
    case $word in
      {}) opt=$word ;;
      -*) ;;
      *) ctx="$ctx $word" ;;
    esac
  done"#,
        takes_value.join("|")
    )
    .unwrap();
    out.push_str(if bash {
        r#"  if [[ $cur == --*=* ]]; then
    opt=${cur%%=*}; prefix=$opt=; cur=${cur#*=}
  elif [[ $opt && $cur == = ]]; then
    cur=''
  fi
"#
    } else {
        r#"  if [[ $PREFIX == --*=* ]]; then opt=${PREFIX%%=*}; compset -P '*='; fi
"#
    });
    out.push_str("  case $ctx in\n");
    for (path, cmd) in nodes {
        let mut candidates = candidates(cmd);
        writeln!(out, "    '{path}')\n      case $opt in").unwrap();
        for arg in visible(cmd).filter(|a| !a.is_positional()) {
            let keys = names(arg).collect::<Vec<_>>();
            if arg.get_action().takes_values() {
                write!(out, "        {}) ", keys.join("|")).unwrap();
                if arg.get_value_hint() == ValueHint::FilePath {
                    out.push_str(if bash {
                        "files=1 ;;\n"
                    } else {
                        "_files; return ;;\n"
                    });
                } else {
                    writeln!(out, "choices=({}) ;;", values(arg).join(" ")).unwrap();
                }
            }
            candidates.extend(keys);
        }
        writeln!(
            out,
            "        '') choices=({}) ;;\n      esac ;;",
            candidates.join(" ")
        )
        .unwrap();
    }
    out.push_str(if bash {
        r#"  esac
  if (( files )); then
    while IFS= read -r choice; do
      COMPREPLY+=("$prefix$choice")
    done < <(compgen -f -- "$cur")
    return 0
  fi
  (( ${#choices[@]} )) || return 0
  for choice in "${choices[@]}"; do
    [[ $choice == "$cur"* ]] && COMPREPLY+=("$prefix$choice")
  done
  return 0
}
complete -o filenames -F _agnost_completions agnost
"#
    } else {
        r#"  esac
  compadd -- "${choices[@]}"
}
if [[ $funcstack[1] == _agnost ]]; then
  _agnost "$@"
else
  compdef _agnost agnost
fi
"#
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_exposes_its_own_flags_and_values_in_all_scripts() {
        let mut root = Cli::command();
        root.build();
        let mut nodes = Vec::new();
        visit(&root, root.get_name().into(), &mut nodes);
        for &shell in CompletionShell::value_variants() {
            let script = generate(shell);
            let fish = matches!(shell, CompletionShell::Fish);
            for (path, cmd) in &nodes {
                let section = if fish {
                    script
                        .lines()
                        .filter(|line| line.contains(&format!("__agnost_at \"{path}\"")))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    script
                        .split_once(&format!("'{path}')"))
                        .unwrap()
                        .1
                        .split_once("esac ;;")
                        .unwrap()
                        .0
                        .to_owned()
                };
                let tokens = section
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                    .collect::<Vec<_>>();
                let check = |word: &str| {
                    assert!(
                        tokens.contains(&word),
                        "{path}: missing {word} in {section}"
                    )
                };
                for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set()) {
                    check(sub.get_name());
                }
                for arg in cmd.get_arguments().filter(|a| !a.is_hide_set()) {
                    if let Some(long) = arg.get_long() {
                        check(&format!("{}{long}", if fish { "" } else { "--" }));
                    }
                    if let Some(short) = arg.get_short() {
                        check(&format!("{}{short}", if fish { "" } else { "-" }));
                    }
                    for value in arg
                        .get_possible_values()
                        .iter()
                        .filter(|v| !v.is_hide_set())
                    {
                        check(value.get_name());
                    }
                }
            }
        }
    }
}
