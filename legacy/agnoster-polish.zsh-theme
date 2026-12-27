# vim:ft=zsh ts=2 sw=2 sts=2
#
# agnoster-polish.zsh-theme
# Modern Two-Line Powerline Zsh Theme (based on agnoster/agnoster-zsh-theme)
#
# Highlights:
# - Two-line layout: full horizontal input space on line 2, always left-aligned
# - Tuned 256-color muted dark palette (crisp readability across terminal themes)
# - Seamless Conda (including base) & Python virtualenv segment (no emojis, no plain-text prefix)
# - Single-pass fast Git status (branch, tag, detached HEAD, ahead/behind, staged/unstaged)
# - Right-aligned slow command duration (>= 2s) and wall-clock time on line 1

setopt prompt_subst extended_glob
zmodload zsh/datetime 2>/dev/null
autoload -Uz add-zsh-hook

# Prevent Conda and Python venv from prepending plain-text "(env) " outside the prompt
export CONDA_CHANGEPS1=false
export VIRTUAL_ENV_DISABLE_PROMPT=1

### Theme Configuration (override any of these in ~/.zshrc)

# Frame & Input Arrow (256-color codes)
: ${AGNOSTER_FRAME_FG:=240}          # #585858 subtle dark gray for ╭─ / ╰─
: ${AGNOSTER_PROMPT_OK_FG:=78}       # #5fd787 mint green for ❯ on success
: ${AGNOSTER_PROMPT_ERR_FG:=203}     # #ff5f5f bright coral red for ❯ on error

# Status segment (exit code / root / background jobs)
: ${AGNOSTER_STATUS_ERR_BG:=131}     # #af5f5f muted coral dark red
: ${AGNOSTER_STATUS_ERR_FG:=255}     # #eeeeee bright white
: ${AGNOSTER_STATUS_BG:=236}         # #303030 dark charcoal (when exit=0, jobs/root only)
: ${AGNOSTER_STATUS_ROOT_FG:=221}    # #ffd75f warm gold
: ${AGNOSTER_STATUS_JOB_FG:=110}     # #87afd7 soft sky blue

# Virtualenv & Conda segment (shows base by default; set to false to hide base)
: ${AGNOSTER_VENV_BG:=60}            # #5f5f87 smoky purple
: ${AGNOSTER_VENV_FG:=255}           # #eeeeee bright white
: ${AGNOSTER_SHOW_CONDA_BASE:=true}

# User@Host context segment (hidden locally when matching DEFAULT_USER)
: ${AGNOSTER_CONTEXT_BG:=237}        # #3a3a3a slate dark gray
: ${AGNOSTER_CONTEXT_FG:=252}        # #d0d0d0 soft silver

# Directory segment
: ${AGNOSTER_DIR_BG:=24}             # #005f87 deep ocean steel blue
: ${AGNOSTER_DIR_FG:=255}            # #eeeeee bright white
: ${AGNOSTER_DIR_FORMAT:='%(5~|…/%3~|%~)'}

# Git segment
: ${AGNOSTER_GIT_CLEAN_BG:=71}       # #5faf5f sage green
: ${AGNOSTER_GIT_CLEAN_FG:=232}      # #080808 deep charcoal
: ${AGNOSTER_GIT_DIRTY_BG:=179}      # #d7af5f warm amber gold
: ${AGNOSTER_GIT_DIRTY_FG:=232}      # #080808 deep charcoal
: ${AGNOSTER_GIT_BRANCH_STATUS:=true}

# Right-hand auxiliary info on Line 1
: ${AGNOSTER_CMD_THRESHOLD:=2}       # Show command duration when >= N seconds
: ${AGNOSTER_DURATION_FG:=179}       # #d7af5f warm amber gold
: ${AGNOSTER_TIME_FG:=242}           # #6c6c6c cool dark gray
: ${AGNOSTER_SHOW_TIME:=true}
: ${AGNOSTER_TIME_FORMAT:='%D{%H:%M}'}

# Segment order (upstream agnoster-compatible array customization)
if (( ! ${+AGNOSTER_PROMPT_SEGMENTS} )); then
  typeset -aHg AGNOSTER_PROMPT_SEGMENTS=(
    prompt_status
    prompt_virtualenv
    prompt_context
    prompt_dir
    prompt_git
    prompt_end
  )
fi

### Powerline & Monochrome Symbols (no emojis)

CURRENT_BG='NONE'
SEGMENT_SEPARATOR=$'\ue0b0'          # 
SEGMENT_SUBSEPARATOR=$'\ue0b1'       # 

### Segment Drawing Primitives

prompt_segment() {
  local bg fg
  [[ -n $1 ]] && bg="%K{$1}" || bg="%k"
  [[ -n $2 ]] && fg="%F{$2}" || fg="%f"
  if [[ $CURRENT_BG != 'NONE' && $1 != $CURRENT_BG ]]; then
    print -rn -- " ${bg}%F{$CURRENT_BG}${SEGMENT_SEPARATOR}${fg} "
  elif [[ $CURRENT_BG != 'NONE' && $1 == $CURRENT_BG ]]; then
    print -rn -- " ${bg}${fg}${SEGMENT_SUBSEPARATOR} "
  else
    print -rn -- "${bg}${fg} "
  fi
  CURRENT_BG=$1
  [[ -n $3 ]] && print -rn -- "$3"
}

prompt_end() {
  if [[ -n $CURRENT_BG && $CURRENT_BG != 'NONE' ]]; then
    print -rn -- " %k%F{$CURRENT_BG}${SEGMENT_SEPARATOR}"
  else
    print -rn -- "%k"
  fi
  print -rn -- "%f"
  CURRENT_BG='NONE'
}

### Built-in Segments

# Status: numeric non-zero exit code, root privilege, background jobs
prompt_status() {
  local -a symbols
  local base_fg="255"
  [[ $RETVAL -ne 0 ]] && base_fg="$AGNOSTER_STATUS_ERR_FG"

  if [[ $RETVAL -ne 0 ]]; then
    symbols+=$'\u2718'" $RETVAL"
  fi
  if [[ $UID -eq 0 ]]; then
    symbols+="%F{$AGNOSTER_STATUS_ROOT_FG}#%F{$base_fg}"
  fi
  if (( ${#jobstates} > 0 )); then
    symbols+="%F{$AGNOSTER_STATUS_JOB_FG}"$'\u2699'"%F{$base_fg}"
  fi

  if (( ${#symbols} > 0 )); then
    if [[ $RETVAL -ne 0 ]]; then
      prompt_segment "$AGNOSTER_STATUS_ERR_BG" "$AGNOSTER_STATUS_ERR_FG" "${(j: :)symbols}"
    else
      prompt_segment "$AGNOSTER_STATUS_BG" "$base_fg" "${(j: :)symbols}"
    fi
  fi
}

# Virtualenv & Conda: clean text name (includes base when AGNOSTER_SHOW_CONDA_BASE=true)
prompt_virtualenv() {
  local env_name=""
  local conda_env="${CONDA_DEFAULT_ENV:t}"
  if [[ "$AGNOSTER_SHOW_CONDA_BASE" != "true" && "$conda_env" == "base" ]]; then
    conda_env=""
  fi

  if [[ -n "$VIRTUAL_ENV" ]]; then
    local venv_name="${VIRTUAL_ENV:t}"
    if [[ -n "$conda_env" && "$conda_env" != "base" ]]; then
      env_name="${conda_env}:${venv_name}"
    else
      env_name="${venv_name}"
    fi
  elif [[ -n "$conda_env" ]]; then
    env_name="${conda_env}"
  fi

  if [[ -n "$env_name" ]]; then
    prompt_segment "$AGNOSTER_VENV_BG" "$AGNOSTER_VENV_FG" "${env_name:gs/%/%%}"
  fi
}

# Context: user@hostname (only shown on SSH or when user != DEFAULT_USER or root)
prompt_context() {
  if [[ "$USERNAME" != "$DEFAULT_USER" || -n "$SSH_CLIENT" || -n "$SSH_TTY" || $UID -eq 0 ]]; then
    prompt_segment "$AGNOSTER_CONTEXT_BG" "$AGNOSTER_CONTEXT_FG" "%(!.%F{$AGNOSTER_STATUS_ROOT_FG}.)%n@%m%F{$AGNOSTER_CONTEXT_FG}"
  fi
}

# Directory: smart path truncation
prompt_dir() {
  prompt_segment "$AGNOSTER_DIR_BG" "$AGNOSTER_DIR_FG" "$AGNOSTER_DIR_FORMAT"
}

# Git: fast single-pass status via porcelain v2
prompt_git() {
  (( $+commands[git] )) || return
  if [[ "$(command git config --get oh-my-zsh.hide-status 2>/dev/null)" == "1" ]]; then
    return
  fi

  local -a git_args=(status --porcelain=v2 --branch)
  if [[ "$DISABLE_UNTRACKED_FILES_DIRTY" == "true" ]]; then
    git_args+=(-uno)
  else
    git_args+=(-unormal)
  fi

  local status_output
  status_output="$(command git "${git_args[@]}" 2>/dev/null)" || return

  local oid="" head="" ahead=0 behind=0
  local has_staged=0 has_unstaged=0 has_untracked=0
  local line
  for line in "${(@f)status_output}"; do
    case "$line" in
      '# branch.oid '*)
        oid="${line#\# branch.oid }"
        ;;
      '# branch.head '*)
        head="${line#\# branch.head }"
        ;;
      '# branch.ab '*)
        local ab="${line#\# branch.ab }"
        local a_str="${ab%% *}"
        local b_str="${ab#* }"
        ahead="${a_str#+}"
        behind="${b_str#-}"
        ;;
      [12]' '*)
        [[ "${line[3]}" != "." ]] && has_staged=1
        [[ "${line[4]}" != "." ]] && has_unstaged=1
        ;;
      'u '*)
        has_staged=1
        has_unstaged=1
        ;;
      '? '*)
        has_untracked=1
        ;;
    esac
  done

  local branch_char=$'\ue0a0'        # 
  local ref_display=""
  if [[ "$head" == "(detached)" ]]; then
    local tag
    tag="$(command git describe --exact-match --tags HEAD 2>/dev/null)"
    if [[ -n "$tag" ]]; then
      ref_display=$'\u25c8'" ${tag:gs/%/%%}"
    elif [[ -n "$oid" && "$oid" != "(initial)" ]]; then
      ref_display=$'\u27a6'" ${oid[1,7]}"
    else
      ref_display="${branch_char} HEAD"
    fi
  else
    ref_display="${branch_char} ${head:gs/%/%%}"
  fi

  local marks=""
  if [[ "$AGNOSTER_GIT_BRANCH_STATUS" == "true" ]]; then
    (( ahead > 0 )) && marks+=$'\u21e1'
    (( behind > 0 )) && marks+=$'\u21e3'
  fi
  (( has_unstaged || has_untracked )) && marks+=$'\u00b1'
  (( has_staged )) && marks+=$'\u271a'
  [[ -n "$marks" ]] && marks=" ${marks}"

  local mode=""
  local repo_path
  repo_path="$(command git rev-parse --git-dir 2>/dev/null)"
  if [[ -n "$repo_path" ]]; then
    if [[ -e "${repo_path}/BISECT_LOG" ]]; then
      mode=" <B>"
    elif [[ -e "${repo_path}/MERGE_HEAD" ]]; then
      mode=" >M<"
    elif [[ -e "${repo_path}/rebase" || -e "${repo_path}/rebase-apply" || -e "${repo_path}/rebase-merge" ]]; then
      mode=" >R>"
    fi
  fi

  if (( has_staged || has_unstaged || has_untracked )); then
    prompt_segment "$AGNOSTER_GIT_DIRTY_BG" "$AGNOSTER_GIT_DIRTY_FG" "${ref_display}${marks}${mode}"
  else
    prompt_segment "$AGNOSTER_GIT_CLEAN_BG" "$AGNOSTER_GIT_CLEAN_FG" "${ref_display}${marks}${mode}"
  fi
}

### Command Execution Timer Hooks

typeset -g _AGNOSTER_CMD_START=""
typeset -g _AGNOSTER_LAST_DURATION=""

_agnoster_polish_format_duration() {
  local d=$1
  if (( d >= 3600 )); then
    local total=${d%.*}
    printf "%dh %02dm %02ds" $(( total / 3600 )) $(( (total % 3600) / 60 )) $(( total % 60 ))
  elif (( d >= 60 )); then
    local total=${d%.*}
    printf "%dm %02ds" $(( total / 60 )) $(( total % 60 ))
  else
    printf "%.1fs" "$d"
  fi
}

_agnoster_polish_preexec() {
  [[ -n "$EPOCHREALTIME" ]] && _AGNOSTER_CMD_START=$EPOCHREALTIME
}

_agnoster_polish_precmd() {
  if [[ -n "$_AGNOSTER_CMD_START" && -n "$EPOCHREALTIME" ]]; then
    local elapsed=$(( EPOCHREALTIME - _AGNOSTER_CMD_START ))
    _AGNOSTER_CMD_START=""
    if (( elapsed >= AGNOSTER_CMD_THRESHOLD )); then
      _AGNOSTER_LAST_DURATION="$(_agnoster_polish_format_duration "$elapsed")"
    else
      _AGNOSTER_LAST_DURATION=""
    fi
  else
    _AGNOSTER_LAST_DURATION=""
  fi
}

add-zsh-hook -D preexec _agnoster_polish_preexec 2>/dev/null
add-zsh-hook -D precmd _agnoster_polish_precmd 2>/dev/null
add-zsh-hook preexec _agnoster_polish_preexec
add-zsh-hook precmd _agnoster_polish_precmd

### Visible Width Calculation & Two-Line Assembly

_agnoster_polish_visible_width() {
  local expanded="${(%)1}"
  local plain="${expanded//$'\e'\[[0-9;]#[a-zA-Z]/}"
  local pad="${(mr:1000:: :)plain}"
  REPLY=$(( 1000 - (${#pad} - ${#plain}) ))
}

build_prompt() {
  CURRENT_BG='NONE'
  local segment
  for segment in "${AGNOSTER_PROMPT_SEGMENTS[@]}"; do
    [[ -n "$segment" ]] && "$segment"
  done
}

_agnoster_polish_build_line1() {
  RETVAL=$?
  local left="%F{$AGNOSTER_FRAME_FG}"$'\u256d\u2500'"%f$(build_prompt)"

  local -a right_parts
  if [[ -n "$_AGNOSTER_LAST_DURATION" ]]; then
    right_parts+="%F{$AGNOSTER_DURATION_FG}${_AGNOSTER_LAST_DURATION}%f"
  fi
  if [[ "$AGNOSTER_SHOW_TIME" == "true" ]]; then
    right_parts+="%F{$AGNOSTER_TIME_FG}${AGNOSTER_TIME_FORMAT}%f"
  fi

  if (( ${#right_parts} == 0 )); then
    print -rn -- "$left"
    return
  fi

  local sep=" %F{$AGNOSTER_TIME_FG}"$'\u2502'"%f "
  local right="${(pj:$sep:)right_parts}"

  local REPLY=0
  _agnoster_polish_visible_width "$left"
  local left_w=$REPLY
  _agnoster_polish_visible_width "$right"
  local right_w=$REPLY

  local total_cols=$(( ${COLUMNS:-80} - ${ZLE_RPROMPT_INDENT:-1} ))
  local pad_w=$(( total_cols - left_w - right_w ))

  if (( pad_w >= 2 )); then
    print -rn -- "${left}${(l:$pad_w:: :)}${right}"
  else
    print -rn -- "$left"
  fi
}

PROMPT='%{%f%b%k%}$(_agnoster_polish_build_line1)'$'\n''%F{$AGNOSTER_FRAME_FG}'$'\u2570\u2500''%(?.%F{$AGNOSTER_PROMPT_OK_FG}.%F{$AGNOSTER_PROMPT_ERR_FG})'$'\u276f''%f '
RPROMPT=''
