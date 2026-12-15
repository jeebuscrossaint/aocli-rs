# aocli completions for bash
_aocli() {
    local cur=${COMP_WORDS[COMP_CWORD]} prev=${COMP_WORDS[COMP_CWORD-1]}
    local cmds="fetch view submit stars open login logout status completions help"
    case $prev in
        -o|--output) COMPREPLY=($(compgen -f -- "$cur")); return ;;
        -p|--part) COMPREPLY=($(compgen -W "1 2" -- "$cur")); return ;;
        -y|--year|-d|--day|--session) return ;;
    esac
    local cmd="" i w
    for ((i = 1; i < COMP_CWORD; i++)); do
        w=${COMP_WORDS[i]}
        case $w in
            -y|--year|-d|--day|--session|-o|--output|-p|--part) ((i++)) ;;
            -*) ;;
            *) cmd=$w; break ;;
        esac
    done
    local opts="-y --year -d --day --session --no-color -h --help"
    case $cmd in
        "") COMPREPLY=($(compgen -W "$cmds -V --version $opts" -- "$cur")) ;;
        fetch|f) COMPREPLY=($(compgen -W "$opts -o --output -f --force" -- "$cur")) ;;
        view|v|read) COMPREPLY=($(compgen -W "$opts -f --force --no-pager" -- "$cur")) ;;
        submit|s) COMPREPLY=($(compgen -W "$opts -p --part -f --force" -- "$cur")) ;;
        completions) COMPREPLY=($(compgen -W "bash zsh fish" -- "$cur")) ;;
        help) COMPREPLY=($(compgen -W "$cmds" -- "$cur")) ;;
        *) COMPREPLY=($(compgen -W "$opts" -- "$cur")) ;;
    esac
}
complete -F _aocli aocli
