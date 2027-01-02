# Artoo's terminal: bash starts with this file (--init-file) in place of ~/.bashrc. It loads what your system's own
# terminal would — a login shell's files on macOS, an interactive one's elsewhere —, then marks each prompt and command for Artoo: OSC 133 at each prompt (A), where
# the command line begins (B), its output (C) and its end with the exit code (D); OSC 633;E the command line; OSC 7
# the folder. Nothing is written to your files.
case "$OSTYPE" in
  darwin*)
    if [ -r /etc/profile ]; then . /etc/profile; fi
    for _artoo_file in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
      if [ -r "$_artoo_file" ]; then . "$_artoo_file"; break; fi
    done
    unset _artoo_file
    ;;
  *)
    # The session's files were read as you signed in, and /etc/profile would set the PATH back.
    if [ -r /etc/bash.bashrc ]; then . /etc/bash.bashrc; fi
    if [ -r "$HOME/.bashrc" ]; then . "$HOME/.bashrc"; fi
    ;;
esac

_artoo_running=
_artoo_in_prompt=

_artoo_escape() {
  local s="${1//\\/\\\\}"
  s="${s//;/\\x3b}"
  s="${s//$'\n'/\\x0a}"
  printf '%s' "$s"
}

_artoo_prompt() {
  local ret=$?
  _artoo_in_prompt=1
  if [ -n "$_artoo_running" ]; then
    printf '\e]133;D;%s\a' "$ret"
    _artoo_running=
  fi
  printf '\e]7;file://%s%s\a\e]133;A\a' "$HOSTNAME" "${PWD// /%20}"
  case "$PS1" in
    *$'\e]133;B\a'*) ;;
    *) PS1="$PS1\[\e]133;B\a\]" ;;
  esac
  return $ret
}

_artoo_preexec() {
  [ -n "$COMP_LINE" ] && return
  [ -n "$_artoo_in_prompt" ] && return
  [ -n "$_artoo_running" ] && return
  _artoo_running=1
  local line
  line=$(HISTTIMEFORMAT= builtin history 1 | sed 's/^ *[0-9]* *//')
  printf '\e]633;E;%s\a\e]133;C\a' "$(_artoo_escape "$line")"
}

_artoo_prompt_done() {
  _artoo_in_prompt=
}

PROMPT_COMMAND="_artoo_prompt${PROMPT_COMMAND:+;$PROMPT_COMMAND};_artoo_prompt_done"
trap '_artoo_preexec' DEBUG
