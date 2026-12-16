#!/usr/bin/env bash

# Licensed under the Apache License, Version 2.0 or the MIT License.
# SPDX-License-Identifier: Apache-2.0 OR MIT
# Copyright Tock Contributors 2026.
#
# Checks that every Cargo.lock lockfile in the repository (as found by
# `tools/build/list_lock.sh`) is current. For each out-of-date lockfile, prints
# the diff that Cargo would apply to it.
#
# Note: lockfiles which are found to be out-of-date are updated in place.
#
# Must be run from the repository root.

# Verify that we're running in the base directory
if [ ! -x tools/ci/check_lockfiles.sh ]; then
    echo ERROR: $0 must be run from the tock repository root.
    echo ""
    exit 1
fi

# Essentially there's two ways in which a Cargo.lock could be out-of-sync:
#
# - It plainly doesn't correspond to the git ref that was pushed to CI. This can
#   happen when updating dependencies or the set of crates in the workspace, but
#   not checking in the updated Cargo.lock. Then the remedy is simple: run a
#   command like `cargo check` to update the lockfile, and check it into git.
#
# - It does correspond to the git ref that was pushed to CI. However, for GH
#   Actions run in response to the `pull_request` event, GitHub doesn't build
#   the pushed ref -- it instead builds the merged result of the pushed ref
#   merged into current target branch revision (e.g., master).
#
#   This can potentially result in conflicts: for instance, if two crates rely
#   on different versions of a common sub-dependency, but the git merge
#   algorithm were to simply include both instances in the lockfile, then this
#   needs to be resolved by rebasing on the target branch, and manually fixing
#   the lockfile (either using cargo check or editing it).
#
# The latter case is probably less likely to cause issues, but also more
# confusing to users. So we want to provide universal guidance that always works
# for these kinds of errors: when in doubt, simply rebase and run cargo check,
# and check in the resulting lockfile.

let FAIL=0
ORIG_LOCKFILE="$(mktemp)"

for d in $(tools/build/list_lock.sh); do
    echo "Checking that \`$d/Cargo.lock\` is current..."
    if (cd "$d" && cargo metadata --locked --format-version 1 > /dev/null); then
        continue
    fi

    echo
    echo "Running \"cargo metadata\" in \"$d\" to compute lockfile diff..."
    echo
    cp "$d/Cargo.lock" "$ORIG_LOCKFILE"
    (cd "$d" && cargo metadata -q --format-version 1 > /dev/null)

    echo
    # Attempt to produce helpful messages for when running in GH actions CI:
    if [[ -v GITHUB_BASE_REF ]]; then
        # This is a pull request, building against the merged ref:
        echo \
            "The \"$d/Cargo.lock\" lockfile needs to be updated before this"\
            "pull request can be merged. You can do so by rebasing on this"\
            "PR's target branch (\"$GITHUB_BASE_REF\"), and then running a"\
            "command like \"cargo check\" or \"cargo build\" in \"$d\""\
            "locally. Below is the diff that Cargo attempts to make:"
    else
        # This is not a pull request, building against the ref pushed by the
        # developer:
        echo \
            "The \"$d/Cargo.lock\" lockfile does not match this tree. You can"\
            "fix this issue by running a command like \"cargo check\" or"\
            "\"cargo build\" in \"$d\" locally, and then committing the"\
            "updated lockfile. Below is the diff that Cargo attempts to make:"
    fi
    echo

    diff "$ORIG_LOCKFILE" "$d/Cargo.lock"
    echo
    let FAIL=FAIL+1
done

rm -f "$ORIG_LOCKFILE"

if [[ $FAIL -ne 0 ]]; then
    echo "$(tput bold 2>/dev/null)$FAIL lockfile(s) are out-of-date.$(tput sgr0 2>/dev/null)"
    exit 1
fi

echo "All lockfiles are current."
