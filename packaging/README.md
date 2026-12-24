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

Pushes never sign. The `sign` job runs only when somebody starts the workflow by hand on `main` and the variable `SIGNING_READY` is `true`. Such a run uses no caches, and signs only what it built itself. If you press "Re-run failed jobs", GitHub keeps [the same commit](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs), and the job can only fetch files kept by that same run.

None of this has been tried with a real certificate. To set it up, as the owner, in this order:

1. In the repository's settings, create the environment `release-signing`. If it exists already, check that it has no rules or secrets that you did not add.
2. Under "Deployment branches", choose "Selected branches and tags" and add only the branch `main`.
3. Under "Required reviewers", add yourself. Leave "Prevent self-review" off if nobody else can start the run. Turn off "Allow administrators to bypass configured protection rules".
4. Add the secrets below to that environment only. Never add them as repository secrets, because a workflow on any branch can read those.
5. At SignPath, limit the `release-signing` policy to the branch `main` of this repository.
6. Last, add the repository variable `SIGNING_READY` with the value `true`.

| Kind | Name | What it is |
| --- | --- | --- |
| secret | `MACOS_CERTIFICATE` | a "Developer ID Application" certificate and its key, as a `.p12` file in base64 |
| secret | `MACOS_CERTIFICATE_PASSWORD` | the password of that file |
| secret | `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER` | an App Store Connect API key: the text of the `.p8` file, its ID and its issuer |
| secret | `SIGNPATH_API_TOKEN` | a token of a SignPath user who may submit |
| variable | `SIGNPATH_ORGANIZATION_ID` | the organisation's ID at SignPath |

SignPath needs a project `open-physics-tracker`, with artifact configurations `programs` (a zip of our two programs) and `setup` (a zip of the installer). [Its terms](https://signpath.org/terms.html) for free signing of open source say that somebody approves every request, and that programs from elsewhere, such as ffmpeg, are not signed with it.

A system without its secret gets an unsigned file, named as such.
