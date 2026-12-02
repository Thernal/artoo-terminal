# Artoo's terminal marks: OSC 133 at each prompt (A), where the command line begins (B), its output (C) and its end
# with the exit code (D); OSC 633;E the command line itself; OSC 7 the folder. Artoo draws a mark at each prompt from
# them, pins a long command over its output and says how it ended.
'builtin' 'typeset' -g _artoo_running=''

_artoo_escape() {
  local s="${1//\\/\\\\}"
  s="${s//;/\\x3b}"
  s="${s//$'\n'/\\x0a}"
  builtin print -rn -- "$s"
}

_artoo_precmd() {
  local ret=$?
  if [[ -n "$_artoo_running" ]]; then
    builtin print -n -- "\e]133;D;$ret\a"
    _artoo_running=''
  fi
  builtin print -n -- "\e]7;file://${HOST}${PWD// /%20}\a\e]133;A\a"
  # B where the prompt ends: added again when a theme sets PS1 anew.
  [[ "$PS1" == *$'\e]133;B\a'* ]] || PS1="$PS1%{"$'\e]133;B\a'"%}"
}

_artoo_preexec() {
  # printf's %s, not print: print would read the escapes back (`\x3b` becoming `;` again).
  builtin printf '\e]633;E;%s\a\e]133;C\a' "$(_artoo_escape "$1")"
  _artoo_running=1
}

# B again as the line editor starts reading: a theme's own precmd may set PS1 anew after ours (powerlevel10k), and only
# then is the prompt whole and the terminal the editor's.
_artoo_line_init() {
  builtin print -n -- "\e]133;B\a"
}

'builtin' 'autoload' -Uz add-zsh-hook
add-zsh-hook precmd _artoo_precmd
add-zsh-hook preexec _artoo_preexec
if 'builtin' 'autoload' -Uz add-zle-hook-widget 2>/dev/null; then
  add-zle-hook-widget line-init _artoo_line_init
fi
