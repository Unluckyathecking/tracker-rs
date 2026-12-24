# Making the downloads

`.github/workflows/package.yml` builds the programs, packs them, and tries each download on a fresh machine. It installs or unpacks it, checks that no other ffmpeg is there, and reads a clip with its ffmpeg and with the `opt-track` command. The window is still an empty program, so it is only started: once it can open a clip, set `WINDOW_OPENS_CLIPS` in the workflow to `true`, and it opens the clip there too. It publishes nothing: the files are kept with the run.

| System | Download | Needs an administrator |
| --- | --- | --- |
| Windows 10 and 11, 64-bit | installer, and a zip that runs from any folder | no |
| macOS 11 or later, Apple and Intel | disk image: drag the app to Applications | only for the shared Applications folder |
| Linux, 64-bit, glibc 2.35 or later | archive: unpack it and open the program | no |

Each holds the window, the `opt-track` command, our [ffmpeg](ffmpeg/README.md) beside them, and a `licences` folder with ffmpeg's licence, source and configure line, and the notices of every Rust package and font that we use. On macOS that folder is in `Contents/Resources` inside the app.

The window needs OpenGL 2. Windows has that only with a graphics driver, so the window does not open on many virtual machines. The Windows runners have no such driver either, so the workflow installs Mesa's before it opens a clip in the window.

## Unsigned downloads

Files that nobody has signed say `unsigned` in their names. Linux files always do. Windows and macOS warn about unsigned programs. [Apple](https://support.apple.com/guide/mac-help/mh40616/mac) explains how to open one, and [Microsoft](https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/) explains its warning.

## Signing

Pushes and pull requests never sign. The `sign` job runs only when somebody starts the workflow by hand on `main` and the variable `SIGNING_READY` is `true`. Such a run uses no caches, and signs only what it built itself. If you press "Re-run failed jobs", GitHub keeps [the same commit](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs), and the job can only fetch files kept by that same run.

None of this has been tried with a real certificate. To set it up, as the owner, in this order:

1. Protect `main` first, before any secret exists: whoever can push to it can change the workflow that signs. Under "Rules", then "Rulesets", add an active branch ruleset for `main` with an empty bypass list. Turn on "Require a pull request before merging", "Block force pushes", "Restrict deletions", and "Require status checks to pass before merging" with `lint` and every `test (...)` check. Leave out checks that run only when certain files change, because a pull request without them would wait for ever. GitHub [describes each rule](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets).
2. Create the environment `release-signing`. If it exists already, check that it has no rules or secrets that you did not add.
3. Under "Deployment branches", choose "Selected branches and tags" and add only the branch `main`.
4. Under "Required reviewers", add yourself. Leave "Prevent self-review" off if nobody else can start the run. Turn off "Allow administrators to bypass configured protection rules".
5. Add the secrets below to that environment only. Never add them as repository secrets, because a workflow on any branch can read those.
6. At SignPath, add the predefined build system "GitHub.com" to the organisation and [link it to the project](https://docs.signpath.io/trusted-build-systems/github). Then, in the `release-signing` policy, turn on ["Verify origin"](https://docs.signpath.io/origin-verification), and only then set "Allowed branch names" to `main`.
7. Last, add the repository variable `SIGNING_READY` with the value `true`.

Approve each signing run yourself, in person, on GitHub's own page. Never let a tool that is signed in as you do it: that approval is the last check before something is signed in your name.

| Kind | Name | What it is |
| --- | --- | --- |
| secret | `MACOS_CERTIFICATE` | a "Developer ID Application" certificate and its key, as a `.p12` file in base64 |
| secret | `MACOS_CERTIFICATE_PASSWORD` | the password of that file |
| secret | `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER` | an App Store Connect API key: the text of the `.p8` file, its ID and its issuer |
| secret | `SIGNPATH_API_TOKEN` | a token of a SignPath user who may submit |
| variable | `SIGNPATH_ORGANIZATION_ID` | the organisation's ID at SignPath |

SignPath needs a project `open-physics-tracker`, with artifact configurations `programs` (a zip of our two programs) and `setup` (a zip of the installer). [Its terms](https://signpath.org/terms.html) for free signing of open source say that somebody approves every request, and that programs from elsewhere, such as ffmpeg, are not signed with it.

A system without its secret gets an unsigned file, named as such.
