# bash completion for vedi

# Takes compgen's lines as they are: a name may hold spaces, and an
# unquoted $(...) would expand one holding [ or * as a pattern.
_vedi_lines() {
    local line
    while IFS= read -r line; do
        COMPREPLY+=("$line")
    done < <(compgen "$@")
}

_vedi() {
    local IFS=$' \t\n' cur=${COMP_WORDS[COMP_CWORD]} prev=${COMP_WORDS[COMP_CWORD-1]} i
    COMPREPLY=()
    # --flag=value arrives as three words: the flag, =, the value.
    if [[ $cur == = ]]; then
        cur=
    elif [[ $prev == = ]]; then
        prev=${COMP_WORDS[COMP_CWORD-2]}
    fi
    for ((i = 1; i < COMP_CWORD; i++)); do
        if [[ ${COMP_WORDS[i]} == -- ]]; then
            prev=--
        fi
    done
    case $prev in
    --wrap-style)
        COMPREPLY=($(compgen -W 'char word' -- "$cur"))
        return
        ;;
    --view-style)
        COMPREPLY=($(compgen -W 'color plain raw' -- "$cur"))
        return
        ;;
    --utf8)
        COMPREPLY=($(compgen -W 'auto yes no' -- "$cur"))
        return
        ;;
    --default-colors)
        COMPREPLY=($(compgen -W 'mixed palette' -- "$cur"))
        return
        ;;
    --hint-order)
        COMPREPLY=($(compgen -W 'top_down bottom_up' -- "$cur"))
        return
        ;;
    --theme)
        COMPREPLY=($(compgen -W 'default catppuccin-latte catppuccin-mocha dracula gruvbox-dark mono nord solarized-dark solarized-light vedi' -- "$cur"))
        return
        ;;
    --keys)
        COMPREPLY=($(compgen -W 'default vim emacs' -- "$cur"))
        return
        ;;
    --color-on-quit)
        COMPREPLY=($(compgen -W 'auto always never' -- "$cur"))
        return
        ;;
    --search-case)
        COMPREPLY=($(compgen -W 'smart sensitive insensitive' -- "$cur"))
        return
        ;;
    --index-results)
        COMPREPLY=($(compgen -W 'all matches no_matches' -- "$cur"))
        return
        ;;
    --line-numbers-side)
        COMPREPLY=($(compgen -W 'left right' -- "$cur"))
        return
        ;;
    --completion)
        COMPREPLY=($(compgen -W 'bash zsh fish' -- "$cur"))
        return
        ;;
    --search | --search-backward | --filter)
        return
        ;;
    --one-page-rows-below | --history-size | --scrolled-by | --cursor-row | --cursor-col | --tab-width | --tab-stops | --wrap-width | --jump-row | --pin | --header | --pin-columns)
        return
        ;;
    --clipboard-cmd | --edit-cmd | --open-link-cmd | --open-cmd)
        _vedi_lines -c -- "$cur"
        return
        ;;
    esac
    if [[ $cur == -* && $prev != -- ]]; then
        COMPREPLY=($(compgen -W '
            -S --wrap --no-wrap --wrap-style --wrap-width
            -F --quit-if-one-page --no-quit-if-one-page --one-page-rows-below
            --page-quits-at-end --no-page-quits-at-end
            --keep-view-on-quit --no-keep-view-on-quit --color-on-quit --history-size
            --auto-reload --no-auto-reload
            --search --search-backward --filter --search-negate --index
            --scrolled-by --cursor-row --cursor-col
            --clipboard-cmd --no-clipboard-cmd
            --edit-cmd --no-edit-cmd
            --open-link-cmd --no-open-link-cmd
            --copy-on-select --no-copy-on-select
            --extend-selection --no-extend-selection
            --open-cmd --no-open-cmd
            --tab-width --tab-stops
            --edge-markers --no-edge-markers
            --squeeze-blank-lines --no-squeeze-blank-lines
            --join-files --no-join-files
            --file-separators --no-file-separators
            --end-markers --no-end-markers
            --index-tree --no-index-tree --index-titles --no-index-titles --index-results
            --scroll-past-end --no-scroll-past-end
            --scrollbar --no-scrollbar
            --status-line --no-status-line --bell --no-bell
            --program-status --no-program-status
            --view-style --utf8 --default-colors --theme --keys --hint-order
            --search-case --search-regex --no-search-regex --jump-row
            --search-as-typed --no-search-as-typed
            --line-numbers --no-line-numbers --line-numbers-side
            --pin --header --pin-columns
            --config --less-flags --secure --about --docs --tutorial --completion
            -h --help -v --version' -- "$cur"))
        return
    fi
    _vedi_lines -f -- "$cur"
}

complete -o filenames -F _vedi vedi
