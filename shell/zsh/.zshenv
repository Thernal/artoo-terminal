# Artoo's terminal: zsh starts here (ZDOTDIR), loads your own .zshenv, then hands ZDOTDIR back to you so your
# .zprofile, .zshrc and .zlogin load as they always do. In an interactive shell it then marks each prompt and
# command for Artoo (integration.zsh). Nothing is written to your files.
if [[ -n "${ARTOO_USER_ZDOTDIR+X}" ]]; then
  'builtin' 'export' ZDOTDIR="$ARTOO_USER_ZDOTDIR"
  'builtin' 'unset' ARTOO_USER_ZDOTDIR
else
  'builtin' 'unset' ZDOTDIR
fi
{
  'builtin' 'typeset' _artoo_file="${ZDOTDIR-$HOME}/.zshenv"
  [[ ! -r "$_artoo_file" ]] || 'builtin' 'source' '--' "$_artoo_file"
} always {
  if [[ -o 'interactive' && -n "${ARTOO_TERMINAL_SHELL-}" ]]; then
    'builtin' 'source' '--' "$ARTOO_TERMINAL_SHELL/zsh/integration.zsh"
  fi
  'builtin' 'unset' _artoo_file
}
