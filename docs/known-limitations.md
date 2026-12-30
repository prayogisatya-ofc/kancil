# Known limitations

## Not verified

- **Windows.** The tests run on GitHub's Windows machines, but nobody has used the window or the installer on Windows 10 or 11 yet. Both ran under Wine only, and Git was not tried there.
- **Real graphics hardware, high-DPI screens and Wayland.** All desktop runs used a virtual X display without a GPU.
- **Publishing to GitHub.** Push, pull and login were tested against a local Git server with password login. The button that creates a repository on GitHub has not run against GitHub.

## Not built

- gRPC and WebSocket requests. The files are shown and left unchanged.
- NTLM, OAuth 1.0 and Akamai EdgeGrid. The settings are kept in the file, but the request is not signed.
- `bru.cookies`, `bru.runRequest`, client certificates, and npm packages beyond the ones in the user guide.
- Most of Bruno's `$random...` variables. Sixteen common ones work; type `{` to see them.
- Automatic updates.

## Behaviour to know

- Secret values and remembered Git tokens are stored as plain text in the settings folder. On Linux only your account can read the file. There is no system keyring support yet.
- Saving a folder or collection file that has no `auth` block can add `auth { mode: inherit }` or `none`. It means the same.
- A script gets no access to the disk outside the collection folder, but it can send requests. Do not run collections that you do not trust.
- The files are not signed, so Windows SmartScreen will warn.
