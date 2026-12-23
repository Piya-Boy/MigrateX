# ADR 0008: Git for Windows User Configuration

- Status: Accepted. The application and its two locations: owner, 2026-12-22, `QUESTIONS.md` Q-020. The file names, include rule and secret rules below are autonomous decisions (`AUTONOMOUS_MODE.md` §3). Reading and classifying implemented 2026-12-23 in `src/migration/strategies/git.rs`.
- Date: 2026-12-23

## Context

The first file-based strategy (Q-015) is Git for Windows' user configuration: `%USERPROFILE%\.gitconfig` and `%USERPROFILE%\.config\git\`. Git can also keep a credential store in that folder.

## Decision

**Files, by name.** `.gitconfig`, and `config`, `ignore` and `attributes` in `.config\git\`. The folder is listed and never copied. `credentials` and `.git-credentials` are never opened.

**Includes.** A file named by `include.path` or `includeIf.<condition>.path` is read only when it is inside `.config\git\`, under the same rules. Every other include is reported. A path with `~` in a name is refused: a Windows short name would reach the credential store. At most 32 includes.

**Redirections.** `HOME`, `HOMEDRIVE` with `HOMEPATH`, `XDG_CONFIG_HOME` and `GIT_CONFIG_GLOBAL` can make Git use other files. They are reported, not followed.

**Secrets.** A file is sensitive when any setting or section name may hold one, and when it is not text or does not parse. Sensitive files are exported only with the secrets authorization and are encrypted (`SECURITY.md` §7.2).

**Reading.** No link or junction is followed; a file is at most 1 MiB; nothing is written.

## Consequences

- A secret under a key none of the rules know is not detected. Detection is where technically possible (`SECURITY.md` §7.2).
- The scan shows it under the development tools row. A variable set only in another program's environment is not seen: MigrateX reads its own.
- One item, "Git user settings", is listed as unsupported, with what to copy by hand in its note (Q-017: reported, never silently skipped). A guided step was not used: its page text speaks of installing and signing in.
- Before `FileBased`: entry paths of included files are the source's own text, and the audit log writes entry paths, so they must be cleaned where logged or shown.
- A package holds one entry per file, `configurations/git/<path from the profile folder>` (`ARCHITECTURE.md` §8), sealed when that file is sensitive. Building refuses when a file could not be read. Restore must check each entry path against the names above before writing: a package is untrusted.
- Restore writes through `migration::engine::git_files`: every path is checked first, each file to be replaced is kept before any write, a file already holding the new bytes is left, and a file is written beside its place and renamed over it.
- Originals (`migration::engine::git_originals`): one numbered record per file and state, never overwritten or deleted; a file that did not exist is recorded as absent. One that may hold a secret is sealed under a new key of its own, kept in a separate folder, so no nonce repeats; the key is on the same disk under the same user (`SECURITY.md` §6.1 "separate where practical"). Others are plain copies the user can read.
- Restore writes only the four named files and the files their includes, followed from those in the package, reach under the destination's profile. Anything else in the package is reported as not read by Git, and an include that points into the old profile does not reach there.
- A crafted `.gitconfig` can include a file named like a script, which is then written: parsing does not tell a script from configuration. The approval must name every file to be written, included ones too, show what will not be written, and say that Git settings can run programs.
- Open (`QUESTIONS.md` Q-026): where the receiving computer approves a restore of a package, and so where the above is shown. The list of settings that run programs is to be taken from the git-config documentation.
- The restore engine writes these files for the item `config:git` restored as files. A file that differs is replaced only under an Overwrite resolution; a file that changes after it was kept is left and counted as failed. A failed file fails the item; one Git would not read leaves it Completed with Warnings. Rollback reports the item as not undone.
- A restore registers one entry per job (`use_cases::back_up_restore`) before it keeps the first original, in `backups/job-<id>/`. Backing up to a storage device is refused; with backup-before-overwrite off, nothing is kept or listed.
- Looking (`git_files::inspect`) and writing share one reading of the destination. A file that would be replaced raises one conflict for the item, offering Overwrite or Keep destination. Verification compares the package's files with the destination, not the restore's report.
- Before anything is written, restore looks for what would send Git on the destination elsewhere: the process environment, the user's saved variables, and the variables the same job is about to save, with `%NAME%` expanded where the value is expandable. If any does, no file is written, the item fails and the report names the variables. Verification applies the same check.
- Not built yet: placing that conflict in the flow (Q-026), showing the files and the settings that run programs before approval, and putting files back. `FileBased` is not offered until these are.
- Restore takes its paths from the package and checks each (`restorable`, then what Git would read), backs up before overwriting, shows settings that run programs (`alias.* = !…`, `core.sshCommand`, `core.hooksPath`, `credential.helper`) in the approval, and reports absolute paths from the old PC without rewriting them.

## Sources (read 2026-12-23)

- https://git-scm.com/docs/git-config (FILES, includes; read in part)
- https://git-scm.com/docs/git (`HOME` on Windows; read in part)
- https://git-scm.com/docs/git-credential-store (`$XDG_CONFIG_HOME/git/credentials`)
- https://git-scm.com/docs/gitignore (default `core.excludesFile`)
