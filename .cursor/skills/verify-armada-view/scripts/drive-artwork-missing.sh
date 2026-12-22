#!/usr/bin/env bash
set -euo pipefail

evidence=target/verify-evidence/artwork-missing
for attempt in 1 2 3; do
    health=$(cargo xtask doctor)
    echo "$health"
    if [[ $health != *" fixture artwork-missing title Armada View - "* ]]; then
        echo "Launch the artwork-missing fixture first." >&2
        exit 1
    fi
    cargo xtask drive artwork-missing

    # The old No game caption can pass xtask's brightness check, but its center is empty.
    centered=$(convert "$evidence/missing.png" -alpha off -crop 500x160+370+460 +repage \
        -format '%[fx:maxima>0.9]' info:)
    if [[ $centered == 1 ]]; then
        echo "Centered caption captured. Check both lines in $evidence/missing.png."
        exit 0
    fi
    if (( attempt < 3 )); then
        stale=$(mktemp -d "$evidence/stale-XXXXXX")
        cp "$evidence/missing.png" "$evidence/missing.title.txt" "$stale/"
        echo "No centered caption yet. Saved the earlier frame in $stale." >&2
    fi
done

echo "Missing-art caption never appeared in $evidence/missing.png." >&2
exit 1
