# Code signing policy

What is signed, by whom, and what a person downloading this program can check for themselves.

## The Windows installer

Today the installer carries no Authenticode signature, and Windows SmartScreen warns about it on
first run. A certificate costs money this project does not take in. This project has applied to
the SignPath Foundation, which signs open-source software for free. Once the certificate is
issued, the installer and the portable build will be signed through SignPath, and this page will
carry the credit that programme asks for: "Free code signing provided by SignPath.io, certificate
by SignPath Foundation".

Only files this repository's release workflow builds from its own source are sent for signing.
Nothing built on a developer's machine, and nothing written by somebody else, is signed under this
project's name.

## The macOS build

The Apple Silicon `.dmg` is signed with an Apple Developer ID certificate and notarized by Apple,
so macOS opens it without "Open Anyway" and names who published it:

```
Developer ID Application: Andrii Lynnyk (2ZPJ5UJULK)
```

Apple issues a Developer ID only to a person or a company, never to an open-source project, so the
certificate is that of Andrii Lynnyk ([@andrey-tut](https://github.com/andrey-tut)), a contributor,
who publishes the macOS build under his name. The certificate and its key are held as secrets of
this repository and used only by the release workflow, from the same tagged commit as every other
file; nothing built on his or anybody's machine is signed with it. Without those secrets the
workflow builds the `.dmg` ad-hoc signed, as it did before, so a fork builds the same way.

Anyone can check a downloaded copy:

```
codesign -dv --verbose=2 "/Applications/Dota 2 Mod Manager.app"
spctl -a -vv -t exec "/Applications/Dota 2 Mod Manager.app"
xcrun stapler validate Dota-2-Mod-Manager-macOS-arm64.dmg
```

The first names the authority above, the second answers `accepted` with `source=Notarized
Developer ID`, and the third finds Apple's notarization ticket stapled to the disk image.

## Team roles

| Role | Who | What they do |
|---|---|---|
| Committers | [@TheFleece](https://github.com/TheFleece), [@Nersaa](https://github.com/Nersaa), [@J0nathan550](https://github.com/J0nathan550), [@h6rd](https://github.com/h6rd), [@HarlordLeg](https://github.com/HarlordLeg) | Write changes. A change reaches `main` only through a pull request, the maintainers' own included |
| Reviewers | [@TheFleece](https://github.com/TheFleece), [@Nersaa](https://github.com/Nersaa), [@J0nathan550](https://github.com/J0nathan550), [@h6rd](https://github.com/h6rd), [@HarlordLeg](https://github.com/HarlordLeg) | Review a pull request from outside the project before merging it: a merge needs write access, so such a change always passes a maintainer. The maintainers' own changes merge once the required checks pass |
| Approvers | [@TheFleece](https://github.com/TheFleece), [@Nersaa](https://github.com/Nersaa), [@J0nathan550](https://github.com/J0nathan550), [@h6rd](https://github.com/h6rd), [@HarlordLeg](https://github.com/HarlordLeg) | Tag a release on a commit of `main`, and approve each signing request once signing is in place |

[@TheFleece](https://github.com/TheFleece) and [@Nersaa](https://github.com/Nersaa) own the
[dota2modmanager](https://github.com/dota2modmanager) organization; the other three hold the Maintain
role on the repository, which does not reach its settings or secrets. The organization requires
two-factor authentication of every member, and all five use it on every service that can publish
anything. [GOVERNANCE.md](GOVERNANCE.md) says who decides what.

## How a release is built

Releases are built only by GitHub Actions, from a tag on a commit of `main`, never on a developer
machine. The commit has to have passed every check in
[`.github/required-checks.json`](../.github/required-checks.json), the same list a pull request
needs before it can merge. The release opens as a draft that nobody outside the project can see.
The installer and the AppImage on it are installed on Windows and Linux by CI and used to install a
mod before the release is published, and a published release cannot be changed afterwards.
[RELEASING.md](RELEASING.md) is the whole procedure.

## What is signed today

**Every published file, by the build itself.** Each release carries `SHA256SUMS`, the SHA-256 of
every file on it, and a Sigstore provenance attestation over that list, made by the release
workflow at the tagged commit. There is no private key on anybody's machine: Sigstore issues a
short-lived certificate to the workflow and records the signature in a public transparency log.

```
gh attestation verify Dota-2-Mod-Manager-Setup.exe --repo dota2modmanager/dota2-mod-manager
```

**The catalog the app reads**, by its author. Mod data carries an ed25519 signature made by the
catalog's own author, against a public key pinned inside the app. An archive is checked against a
SHA-256 from that signed list before it reaches a game folder.

**The file that can change the app after a release**, by this project. `config/app.json` switches
a feature off, shows a notice, names the beta testers and can add a download mirror. It is signed
with an ed25519 key held by [@TheFleece](https://github.com/TheFleece) and pinned in the app; a
copy that does not verify is ignored exactly as if it were unreachable.

## Privacy

This program sends no information about you or your machine, and has no account. The one thing it
reports is a download count: installing a mod from the catalog sends that mod's name to the
catalog's counter, with no identifier, and Settings can switch it off. It contacts the mod catalog,
that counter and the update feed; every address it can contact, what for and when, is listed in
[PRIVACY.md](PRIVACY.md).

## What the program does to a machine

It writes in two places: its own data folder, and the Dota 2 folder, where it adds mod archives to
the language folder the game mounts, can write loose fonts and cursors, and can patch one text
file. Anything it replaces is copied first and restored byte for byte on removal. It asks before
it touches the game folder the first time, and the uninstaller asks what should go with it.

There is no bundled software. [SECURITY.md](../SECURITY.md) says what the program promises and
what it refuses to promise; [docs/assurance-case.md](assurance-case.md) is the argument behind
those promises.

## Third-party components

The app ships two runtime dependencies from npm, React compiled into its window, and three
typefaces, all listed in
[NOTICE](../NOTICE) with their licences, and a CycloneDX SBOM of what each release contains is
published beside the installer. One external tool, Source2Viewer-CLI (MIT), is downloaded only
when a feature needs it, pinned by version and SHA-256, and never bundled.
