# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

*Status: application to SignPath Foundation submitted; until it is accepted, release executables are not signed.*

## What is signed

`kom.exe`, attached to the [GitHub releases](https://github.com/gregoryrochevirt/kom/releases) of this repository.
It is built by [GitHub Actions](.github/workflows/build.yml) on GitHub-hosted runners, only from the sources of
this repository (Rust, no proprietary component, no prebuilt binary from another project). Every signing request
is approved manually by an approver before the release is published.

## Team roles

| Role | Members |
|---|---|
| Committers and reviewers | [Gregory Roche (@gregoryrochevirt)](https://github.com/gregoryrochevirt) |
| Approvers | [Gregory Roche (@gregoryrochevirt)](https://github.com/gregoryrochevirt) |

Contributions from anyone else (pull requests) are reviewed by a reviewer before being merged.
All team members use multi-factor authentication on GitHub and SignPath.

## Privacy policy

This program will not transfer any information to other networked systems unless specifically requested by the
user or the person installing or operating it.

The only network access is the update check: kom asks the GitHub API for the latest release of this repository
(`api.github.com`) and, if the user accepts, downloads it from `github.com`. It is done at startup and when the
user chooses *Check for updates*; the check at startup can be turned off in the tray menu
(*Check for updates at startup*). No personal data, port list or usage data is sent.
GitHub's own privacy statement applies to these requests:
[GitHub General Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
