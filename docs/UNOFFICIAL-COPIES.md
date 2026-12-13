# Unofficial copies

People repack this program with malware and post it on Google Drive, Mega or Telegram, often
under a YouTube video. This page tells you where the real files are, how to check the one you
have, and what the project does about the copies.

## Where the real files are

Only here:

- the [releases page](https://github.com/dota2modmanager/dota2-mod-manager/releases) of this
  repository;
- [dota2modmanager.com](https://dota2modmanager.com), which links to the same files;
- the app's own updater, which downloads from the same releases page.

A file from anywhere else is not ours, whatever it is called and whatever icon it has. Forks with
their own name are fine and credit this project; a file called "Dota 2 Mod Manager" on a file host
is a repack.

## Check the file you have

The release workflow lists every file it published, with its SHA-256, in `SHA256SUMS`, and signs
that list through Sigstore. With the GitHub CLI:

```bash
gh attestation verify Dota-2-Mod-Manager-Setup.exe --repo dota2modmanager/dota2-mod-manager
```

Without it, on Windows, run `Get-FileHash Dota-2-Mod-Manager-Setup.exe` in PowerShell and find
the hash in the `SHA256SUMS` of the release with that version. No line matches: delete the file,
do not run it, and scan the machine if you already did.

## Report a copy

Open an issue, or post in `#mod-manager` on the catalog's
[Discord](https://discord.gg/PBvG8D9MxT), with:

- the link to the page or video that offers it;
- the download link itself;
- if you have it, the file's SHA-256. Do not attach the file.

If you think a copy steals credentials or accounts, open a
[private advisory](https://github.com/dota2modmanager/dota2-mod-manager/security/advisories/new)
instead.

## What the project does

The copies break the licence in several ways at once: they carry our name and icon, they present
the file as ours (section 7(c) of the terms in [NOTICE](../NOTICE)), and they ship without the
source the GPL requires (section 6). Under section 8 of the GPL that ends the uploader's licence,
and a copy they offer after that is made without one.

For each copy, a maintainer:

1. checks the file's hash against every `SHA256SUMS` this project ever published;
2. reports the file to the host (Google Drive, Mega, Dropbox, MediaFire, Telegram) as a copyright
   infringement, and as malware when it carries any;
3. reports the video or post that links it: a copyright or trademark complaint to the platform,
   and a malware report for the link;
4. sends the file's hash and link to the Google Safe Browsing and Microsoft malware report forms,
   so browsers and Windows start warning about it;
5. records the case in [MENTIONS.md](../MENTIONS.md) when a project, not a single upload, is behind
   it.

A fork that published under its own name and only got the credit wrong gets a message first and
time to fix it, as section 8 of the GPL describes.
