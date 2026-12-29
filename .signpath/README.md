# Code signing with SignPath

**Not in use:** the project has no signing certificate, and all builds are unsigned. These steps are kept in case that changes. Signing also needs a "Code signing policy" section in the main README; [SignPath's terms](https://signpath.org/terms) say what belongs in it.

## Setup, once

1. SignPath Foundation accepts the project and provides the organization.
2. In SignPath, create or check the project with the slug `geosetter-rs` and the repository URL `https://github.com/SpamReceiver/geosetter-rs`, and link the predefined trusted build system *GitHub.com*.
3. Add two artifact configurations: slug `app` with the content of [app.xml](app.xml), and slug `installer` with [installer.xml](installer.xml).
4. Check that there are two signing policies, `test-signing` and `release-signing`. `release-signing` must ask for manual approval of every request.
5. Create a CI user in SignPath and let it submit to both policies. It must not be an approver.
6. In GitHub, under **Settings > Secrets and variables > Actions**, add the secret `SIGNPATH_API_TOKEN` (the CI user's token) and the variable `SIGNPATH_ORGANIZATION_ID`. The variable switches signing on.
7. Run the **Windows installer** workflow by hand with **Sign with the SignPath test certificate** ticked.

## Each release

The release workflow stops twice and waits up to 2.5 hours each time for a person to approve in SignPath:

1. the program and the uninstaller,
2. the installer that contains them.

Before approving, check that the request comes from the release workflow and the tag you pushed. If a request is denied or runs out of time, the workflow fails and no draft release is created. It never falls back to unsigned files.

To switch signing off, delete the variable.

## How it works

Windows checks the installer, the program and the uninstaller separately, and SignPath cannot look inside an NSIS installer. So the installer is packed twice: `sign-parts.mjs` first takes out the program and the uninstaller, then puts the signed ones in. Pull requests rehearse this with a throwaway certificate; the installer they offer for download stays unsigned.
