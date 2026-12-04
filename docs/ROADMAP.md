# Roadmap

What this project intends to do next, and what it will not do at all.

Nothing here is a promise with a date on it. One person writes most of this, and a Dota patch can take
a week that was meant for something else. What the list is good for is knowing whether the thing
you want is coming, is coming later, or was decided against on purpose.

The reasoning behind most of these lives in [DECISIONS.md](DECISIONS.md), which also keeps the
gaps this project admits to. This file is reviewed at every release; if something here has
already shipped or has clearly stalled, that is a bug in this file and worth an issue.

## Next

**A signed Windows installer.** SmartScreen warns about every unsigned download, and that warning
is the first thing a new user sees. SignPath Foundation accepted the project on 2026-11-19, after
turning the first application down for public visibility. The Windows build already goes through
SignPath (`code-signing.yml`, `.github/actions/signpath-windows`); releases start being signed
once SignPath has reviewed that setup and issued the release certificate.

**A signed and notarized macOS build.** The .dmg ships unsigned, which costs two things: the first
launch needs Open from the context menu, and the app cannot install its own update, so it offers
the release page instead. `release.yml` signs it with a Developer ID, hardened runtime included,
and notarizes it once the repository holds the certificate's secrets. Apple gives a Developer ID
only to a person or a company, so the certificate is that of a contributor, Andrii Lynnyk, who
publishes the macOS build under his name ([code-signing-policy.md](code-signing-policy.md)). The
app installing its own update on macOS comes after that: it needs the update feed to carry a
macOS archive, signed with the updater key like the others.

What stays missing on macOS whatever happens here is Valve's own part: the Workshop Tools that
compile a model, a custom sound or a texture pack are Windows only, so on a Mac a mod built from
the game's files still installs, while a mod that needs compiling is finished somewhere else.
That is Valve's toolchain, not this project's.

**A download route that does not depend on GitHub.** When GitHub was down for three hours in
August 2026, no mod could be installed at all: every fallback in the app was GitHub wearing a
different hostname. There is a mirror of the catalog now, and the app can be told about further
mirrors without a release. Where the archives live for the long run is still being worked out,
because the catalog grows by tens of megabytes a week and somebody has to pay for that.

**A second home for the source.** Mirroring to Codeberg was set up and then withdrawn, for a
reason written out in [DECISIONS.md](DECISIONS.md). A repository this small should exist in more
than one place, and where is still open.

**The OpenSSF silver and gold badges.** The entry is at passing. Silver was held from 2026-09-23
to 2026-12-02 and was handed back once its form caught up with the retirement of the coverage
gate and the pull request test rule on 2026-11-15: silver asks for 80% statement coverage and a
written rule that every new piece of functionality comes with tests. Gold's answers are not written
yet: it asks for a bus factor of two, a second significant contributor who is not associated
with the first, reviews on at least half of all changes (not required here since 2026-10-02),
and a licence and copyright line in every source file.

## Later

**An Arch package in the AUR.** Releases carry a .deb and an .rpm that run on the distribution's
own WebKitGTK, and `tools/release/gen-aur.js` builds `dota2-mod-manager-bin` from the .deb. What is
left is publishing it, which needs an AUR account.

**Linux caught up with Windows.** The AppImage has shipped since 2.4.0 and CI installs a mod
through it on every change, but Windows has a year of people using it and Linux has months.

**The coverage floor measured on both platforms.** Today it is measured on one, which means a
Windows-only path can lose its test without the floor noticing.

## Not planned

**Statistics that name you, or that you cannot switch off.** The app sends a short anonymous
summary once a day and problem reports when you send them; both are described in
[PRIVACY.md](PRIVACY.md) with their switches. Nothing that identifies a person (Discord ID, Steam
ID, paths, the names of your own mods) will be added, and the off switch stays.

**An account to use the app.** Signing in with Discord is optional and buys exactly two things: a
name on shared presets and, for a few people, the beta channel. Nothing about installing a mod
will ever need it.

**Paid features.** The app is GPL-3.0 and stays whole. There is no plan for a paid tier, a
donation wall in front of a feature, or a sponsor build.

**Hosting mods as if they were ours.** The mods and the catalog belong to
[h6rd/Dota2PornFxWeb](https://github.com/h6rd/Dota2PornFxWeb) and to the people who made them.
The mirror is a copy that keeps installing working when GitHub is not; it is not a store, and
this project does not decide what is in the catalog.

**Cheats, and anything that reaches into the running game.** This app does not inject a DLL, read
or write the game's memory, or hook the client. It will not show you what the game hides from you,
such as enemies in the fog or their cooldowns, and it will not press keys for you. A feature
request in that direction gets closed.

Public data is in scope. Win rates, matchups, item builds and timings are on OpenDota, Dotabuff,
Dota2ProTracker and Stratz for anyone to read, and Dota hands your own match state to any program
through Game State Integration. The hero grids work this way today: they sort heroes by
OpenDota's win rate. A feature that puts the same numbers in front of you counts as quality of
life.

**Support for a game client that is not Valve's.** If Dota did not come from Steam, this app is
not the reason it does not work.
