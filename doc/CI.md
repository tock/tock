Tock Continuous Integration
===========================

This document describes how Tock's continuous integration (CI) is organized
and how to run CI checks locally. For testing on real hardware, see
[Hardware Continuous Integration with Treadmill](TockHardwareCI.md). For what
is expected of a pull request before review, see the
[Pull Request Process](CodeReview.md).

<!-- npm i -g markdown-toc; markdown-toc -i CI.md -->

<!-- toc -->

- [CI Organization](#ci-organization)
  * [The short answer: `make prepush`](#the-short-answer-make-prepush)
  * [The complete CI setup](#the-complete-ci-setup)
    + [`ci-job-*`](#ci-job-)
    + [`ci-setup-*`](#ci-setup-)
    + [`ci-runner-*[-*]`](#ci-runner--)
    + [`ci-all`](#ci-all)

<!-- tocstop -->

Tock leans heavily on automated integration testing and as a project is
generally willing to explore new and novel means of testing for hardware
reliability.

One frequent challenge with CI setups is replicating failures in local
development environments. Tock goes to great lengths to mitigate this as much
as possible. Within reason, the inability to replicate a CI test in a local
development environment shall be considered a bug (however, it is reasonable
that local CI requires the install of non-trivial tooling, so long as there is
a well-documented, reliable path to set up the tooling locally).

## CI Organization

All CI is driven by `make` rules.

Generally, there are a series of fine-grained targets that do the actual tests,
and then a meta layer of rules that are invoked depending on context.

### The short answer: `make prepush`
This is a meta-target that runs what Tock considers the "standard developer CI".
This is the rule that should be run locally before submitting PRs.
It runs the quicker jobs that catch the majority of small errors.
Developers are encouraged to consider wiring this to the
[git pre-push hook](https://git-scm.com/book/en/v2/Customizing-Git-Git-Hooks)
to run automatically when pushing upstream.

### The complete CI setup

All CI is required to support the possibility of parallel make invocation (i.e.
`make -jN`), but is not required to handle multiple independent make processes.

#### `ci-job-*`
To the extent reasonable, individual tests are broken into small atomic units.
All actionable `make` recipes that run tests **must** be in `ci-job-*` rules.
These perform individual, logical actions related only to testing.
These rules **must not** perform any one-off or setup operations.
No automated tooling should invoke job rules directly.
If a CI check fails, developers should be able to run the failed `ci-job-*`
locally, although in certain cases this may require installing supporting
tooling.

#### `ci-setup-*`
These are rules that run any required setup for jobs to succeed.
They may install arbitrary packages or do any other significant labor.
Many jobs may rely on the same setup target.
To the extent possible, setup targets should cache their results to avoid
re-execution.
Setup targets **should** handle upgrades automatically; this may include
automatically clearing caches or other artifacts if needed.
Setup targets **may** handle downgrades, but developers working on experimental
branches may be required to handle these cases manually.
Setup targets are permitted to expect "total ownership" of the directories they
create and manage.

Setup rules may vary between runner and local environments, as they may perform
automatic and possibly invasive (e.g. apt install) operations on runners.

When run locally, setup targets **must** prompt users prior to system-wide
persistent changes.
These prompts **should** be rare, as example, asking the user to install
system-wide development packages needed for a build.
These prompts **must not** generate on every invocation of the setup rule;
that is, setup rules **must** first check if the install has already been
completed and not prompt the user in that case.
If an update or upgrade is required, setup targets **must** prompt before
installing.

#### `ci-runner-*[-*]`
These are targets like `ci-runner-docs` and `ci-runner-github`.
They represent exactly what is run by various CI runners.
For platform with multiple CI rules, like GitHub, the `ci-runner-github` is a
meta target that runs all GitHub checks, while `ci-runner-github-*` are the
rules that match the individual runners.
These targets **must** execute correctly on a local development environment.
Small deviations in behavior between the runner and local execution are
permitted if needed, but should be kept to a minimum.

#### `ci-all`
A meta target that runs every piece of CI possible.
If this passes locally, all upstream CI checks should pass.
