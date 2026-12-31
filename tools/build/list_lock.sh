#!/usr/bin/env bash

# Licensed under the Apache License, Version 2.0 or the MIT License.
# SPDX-License-Identifier: Apache-2.0 OR MIT
# Copyright Tock Contributors 2023-2026.

# Find all directories containing Cargo lockfiles (both for individual crates
# and for the workspace). Prints their paths relative to the repository root.
#
# Inside a git checkout, use `git ls-files` to list both tracked lockfiles and
# untracked, non-ignored ones. This is fast as it only consults the index and
# does not descend into ignored directories (such as `target/`). Outside of a
# git checkout, fall back to `find` while pruning build output directories.
#
# Must be run from the repository root.

if git rev-parse --is-inside-work-tree > /dev/null 2>&1; then
    LOCKFILES="$(git ls-files --cached --others --exclude-standard -- 'Cargo.lock' '*/Cargo.lock')"
else
    LOCKFILES="$(find . \( -name target -o -name .git \) -prune -o -name Cargo.lock -print | sed 's|^\./||')"
fi

for l in $LOCKFILES; do
    # `git ls-files --cached` also lists files deleted from the working tree
    # but not (yet) from the index; skip those.
    if [ -f "$l" ]; then
        dirname "$l"
    fi
done
