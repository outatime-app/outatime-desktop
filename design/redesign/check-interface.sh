#!/usr/bin/env bash
# Usage: design/redesign/check-interface.sh <base-ref>
# Compares the exported windows and globals with the ones on <base-ref>: every property, callback and
# public function that existed must still exist, and Rust must still use every one it used.
# Lines starting with "<" were lost. Exit code 1 when anything was lost.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
base=${1:?base ref}
members() { # stdin: a .slint file. Prints Component.member : type, for exported components, globals and structs.
  awk '/^export (component|global|struct) /{name=$3; on=1} /^component |^struct |^global /{on=0} /^}/{on=0}
       on && /^    (in|out|in-out) property|^    (pure )?callback|^    (pure )?(public )(pure )?function/{l=$0; sub(/[:;{] .*$/,"",l); gsub(/[;{]/,"",l); gsub(/ +/," ",l); print name " " l}
       on && /^    [a-z-]+: [^;]*,$/{l=$0; gsub(/ +/," ",l); print name " field" l}'
}
wanted='^(AlertPopup|TrayPopover|SettingsWindow|SupportToast|SyncToast|JoinToast|Theme|Zoom|Motion|Highlight|TimeFmt|[A-Za-z]+(Item|Entry|Cell)) '
old=$(for f in $(git ls-tree --name-only "$base" ui/ | grep slint$); do git show "$base:$f" | members; done | grep -E "$wanted" | sort -u)
new=$(cat ui/*.slint | members | grep -E "$wanted" | sort -u)
rust() { grep -ohE '\b(on|set|get|invoke)_[a-z_]+\(' | sort -u; }
oldr=$(git grep -hE '\b(on|set|get|invoke)_' "$base" -- 'src/*.rs' | rust); newr=$(grep -rhE '\b(on|set|get|invoke)_' src --include=*.rs | rust)
lost=$( { comm -23 <(echo "$old") <(echo "$new"); comm -23 <(echo "$oldr") <(echo "$newr") | sed 's/^/rust /'; } || true)
echo "$(echo "$old" | wc -l) members on $base, $(echo "$new" | wc -l) now"
# Callbacks that are now called from fewer places than before: each needs an explanation, none may be 0.
calls() { grep -ohE '(root|parent)\.[a-z-]+\(' | sed -E 's/.*\.//; s/\(//' | sort | uniq -c | awk '{print $2, $1}'; }
cb=$(echo "$old" | grep -E '^(AlertPopup|TrayPopover|SettingsWindow|[A-Za-z]+Toast) +callback' | sed -E 's/.*callback ([a-z-]+).*/\1/' | sort -u)
a=$(for f in $(git ls-tree --name-only "$base" ui/ | grep slint$); do git show "$base:$f"; done | calls); b=$(cat ui/*.slint | calls)
count() { awk -v n="$2" '$1==n{print $2; f=1} END{if(!f) print 0}' <<<"$1"; }
for c in $cb; do x=$(count "$a" "$c"); y=$(count "$b" "$c"); if [ "$y" -lt "$x" ]; then echo "fewer calls: $c, $x before, $y now"; if [ "$y" = 0 ]; then lost="$lost
never called: $c"; fi; fi; done
if [ -n "$lost" ]; then echo "$lost" | sed 's/^/< /'; exit 1; fi; echo "nothing lost"
