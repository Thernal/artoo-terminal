# Artoo's terminal marks for fish: OSC 133 at each prompt (A), where the command line begins (B), its output (C) and
# its end with the exit code (D); OSC 633;E the command line; OSC 7 the folder. Loaded only in Artoo's terminal.
if not set -q ARTOO_TERMINAL_SHELL; or not status is-interactive
    exit
end

function __artoo_prompt --on-event fish_prompt
    if set -q __artoo_running
        printf '\e]133;D;%s\a' $__artoo_status
        set -e __artoo_running
    end
    printf '\e]7;file://%s%s\a\e]133;A\a' (hostname) (string replace -a ' ' '%20' -- $PWD)
    # B where the prompt ends: the user's prompt wrapped once it is defined.
    if not functions -q __artoo_user_prompt; and functions -q fish_prompt
        functions -c fish_prompt __artoo_user_prompt
        function fish_prompt
            __artoo_user_prompt
            printf '\e]133;B\a'
        end
    end
end

function __artoo_preexec --on-event fish_preexec
    set -l line (string join \n -- $argv | string replace -a '\\' '\\\\' | string replace -a ';' '\\x3b' | string join '\\x0a')
    printf '\e]633;E;%s\a\e]133;C\a' "$line"
    set -g __artoo_running 1
end

function __artoo_postexec --on-event fish_postexec
    set -g __artoo_status $status
end
