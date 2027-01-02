# Privacy

Dota 2 Mod Manager needs no account and sends nothing that names you. It reports three things,
each described below with its off switch: one download count per catalog mod you install, a short
set of anonymous usage statistics once a day, and the problem reports you send yourself. This page
lists every address the app can contact and why, so you can check each claim against the source.

Everything below is read off the source in this repository. The file it came from is named on
each line; if any of this stops being true, that file changed and this page is wrong.

## What is not collected

- **Nothing that names you.** The app never reads or sends your name, Steam ID, Dota account,
  Discord ID, machine name or hardware. A server sees the IP address of any request made to it;
  ours keep only a keyed hash of it, to limit how much one address can send.
- **No paths and no names of your own mods.** The statistics count the mods you made or imported
  yourself; they never name them. Catalog mods are named by their public catalog key.
- **No full report on its own.** The support report (game path, settings, screenshots, your
  words) goes only when you press *Send* in *Report a problem*. When the app itself crashes, a
  short crash report goes at the next start: the error, the facts the statistics already carry and
  the end of the log without your home folder. *Crash reports without asking* in Settings → Privacy
  switches that off (see below).
- **No advertising, no third-party trackers, no cookies.** There is no tracking script in the
  app, and there is none on [dota2modmanager.com](https://dota2modmanager.com) either.
- **No account.** You do not sign in to use any feature. The one optional sign-in is described
  below and it stores no credentials.

The download counts of the app itself, quoted on the site and in the README, come from GitHub's
own release API, which counts files, not people.

## The download counter

The numbers on the catalog's cards (how many times each mod was downloaded) come from a counter
the catalog's author runs as a Cloudflare Worker, the same one the catalog site counts with.

- **What goes up.** When you install a mod from the catalog, the app sends the counter that mod's
  key, for example `heroes/Spectre Arcana/II`: category, group, name, and the look you picked.
  Several installs close together leave as one request. Nothing else is in it: no id, no
  machine, no settings, no list of what else you have.
- **What comes down.** The public list of counts, `downloads.json`, at most every few minutes,
  kept on disk so the cards still have numbers offline.
- **Switching it off.** Settings → Catalog → *Count my downloads*. Off, nothing goes up; the
  numbers still come down.
- **What the counter sees.** The key above, and what any host sees of any request, your IP
  among it. What the Worker keeps is up to the catalog's author; the app sends it nothing more.
  It publishes downloads totalled by country and by city (Cloudflare places each request), with
  no address or key in those totals; the site's [downloads map](https://dota2modmanager.com/map/)
  draws them.
- **If it is down.** Nothing changes: an install never waits for the counter, and a request
  that fails is dropped, not retried.

The code is `gpui/crates/mm-core/src/catalog/download_stats.rs`. A build only counts when it carries the counter's token,
which the release workflow puts in from a repository secret (`mm-ci stats-token`); a build
you make yourself counts nothing.

## Usage statistics

Once a day the app sends a small JSON to `report.dota2modmanager.com/ping`, a Cloudflare Worker
this project runs. Settings → Privacy → *What is sent* shows that JSON as it would go next.

- **What goes up.** A random install number that lives a year at most (it comes from nothing on your
  computer, and Settings → Privacy makes a new one), the app's version, the system (`win32 x64`),
  the language, installer or portable, beta or not, whether you signed in with Discord (yes or no,
  never who), how many mods are on and how many of them are your own, the catalog keys of the
  catalog mods that are on, how many item builder picks each hero has, and how many times each of
  the app's functions was called since the last day, by the function's internal name
  (`mods:toggle`, `diag:send`). Never what you passed to it. A crash of the app is counted as a
  number (`crash:app`), never with its text; errors that do not crash it are not counted.
- **Why.** To see how many people run an old version after an update, which screens nobody
  opens, which catalog mods people keep on, and which heroes get dressed. A Discord poll answers
  none of that.
- **Which builds send.** Only builds the release workflow makes. A build you compile yourself sends
  nothing, and neither does any run in the test sandbox.
- **Switching it off.** Settings → Privacy → *Anonymous statistics*. Off, nothing goes up, the
  counts kept since the last day are dropped, and the app asks the Worker to delete every raw row
  of this install number (`DELETE /ping/<number>`; only your computer knows the number). *Change*
  next to the install number does the same for the old number. The update that brings the
  statistics says so once and names the switch. The signed remote config can switch it off for
  everybody (`telemetry`).
- **What is kept.** One row per install per day, for 7 days (rows from before 25 December 2026, for
  90). Each night the Worker folds the day
  into totals (users per version, system, language and country; calls per function; installs per
  catalog mod and hero), and those totals are kept. The country is the one Cloudflare places the
  request in. The totals are public at `report.dota2modmanager.com/stats`.
- **What the server logs.** Nothing per request: Cloudflare's invocation logs are switched off for
  this Worker ([its settings](https://github.com/dota2modmanager/dota2-mod-manager/blob/main/tools/ops/report-worker/wrangler.jsonc)), so only the Worker's own errors are kept,
  for at most seven days. The address is seen by Cloudflare, as by any server, and is not kept with
  the statistics.

The code: `gpui/crates/mm-core/src/app/telemetry.rs`, `gpui/crates/mm-core/src/owner/owner_telemetry.rs` and the Worker's
[worker.mjs](https://github.com/dota2modmanager/dota2-mod-manager/blob/main/tools/ops/report-worker/worker.mjs), kept on the main branch.

## Where the app connects, and why

Every request the app makes is to fetch something public, except the download count, the usage statistics and the problem reports above.
None of them carries information about you beyond what any HTTP request unavoidably reveals to
the host it is sent to.

| Host | What for | Where in the code |
|---|---|---|
| `raw.githubusercontent.com` | The mod catalog (`Dota2PornFxWeb`), the fingerprint map, and the remote config that lets a broken feature be switched off without a release. While the app is open it also asks every 10 minutes whether `mods.json` changed, a conditional request (`If-None-Match`) that sends nothing about the user | `gpui/crates/mm-core/src/catalog/mod.rs`, `gpui/crates/mm-core/src/catalog/fingerprints.rs`, `gpui/crates/mm-core/src/catalog/remote_config.rs` |
| `github.com` | Update checks and downloading a new version from Releases | `gpui/crates/mm-core/src/app/updater.rs`, `gpui/crates/mm-core/src/app/portable_update.rs` |
| `cdn.dota2modmanager.com` | A copy of the catalog's preview pictures, the pinned toolchain, and since 2.6.5 the app's own updates, so all of that still works when GitHub is unreachable. Copies of the public lists as well: like and follower counts, community presets, download counts, the event's road | `gpui/crates/mm-core/src/catalog/net_fetch.rs`, `gpui/crates/mm-core/src/catalog/preview_cache.rs`, `gpui/crates/mm-core/src/app/portable_update.rs` |
| `huggingface.co` | Another copy of the catalog's mod archives, kept by the catalog's author, tried after the catalog's own host. It is named in the signed remote config rather than in the app, and a download from it counts only if it matches the hash the catalog publishes | `config/app.json`, `gpui/crates/mm-core/src/catalog/remote_config.rs`, `gpui/crates/mm-core/src/catalog/net_fetch.rs` |
| `dota2modmanager.com` | A mirror of the small catalog files, same reason, and the one copy where a file and its signature are always from the same moment | `gpui/crates/mm-core/src/catalog/net_fetch.rs`, `gpui/crates/mm-core/src/catalog/mod.rs` |
| `edge.dota2modmanager.com` | The way round for a network that blocks `workers.dev`: a call to one of the catalog's `workers.dev` services below that could not connect goes there through this Worker of ours, with the same contents, your catalog session included. It passes the call on and keeps nothing | `gpui/crates/mm-core/src/catalog/edge.rs` |
| `cdn.jsdelivr.net`, `ghproxy.net`, `gh-proxy.com` | Public GitHub mirrors, tried only when the ones above fail. The list itself is remote config, so a mirror that misbehaves can be dropped without a release | `gpui/crates/mm-core/src/catalog/net_fetch.rs` |
| `dota2.fandom.com`, `liquipedia.net` | Item and hero pictures for the free-cosmetics screen, when the game's own files do not have one | `gpui/crates/mm-core/src/catalog/wiki_icons.rs` |
| `d2pfx-counter.hrdqfck.workers.dev` | The catalog's download counter: the counts on the cards, and one hit per catalog install unless you switch counting off (see above). Through the download proxy when one is set | `gpui/crates/mm-core/src/catalog/download_stats.rs` |
| `report.dota2modmanager.com` | The usage statistics once a day unless you switch them off; a problem report only when you press *Send*, and what became of the reports you sent; and the numbers on your profile, only while you show them | `gpui/crates/mm-core/src/owner/owner_report.rs`, `gpui/crates/mm-core/src/app/telemetry.rs`, `gpui/crates/mm-core/src/owner/owner_account.rs` |
| `discord.com`, `cdn.discordapp.com` | **Only** if you press *Sign in with Discord*, and only to read your name and avatar | `gpui/crates/mm-core/src/app/discord_auth.rs` |
| `d2pfx-api.hrdq.workers.dev`, the catalog's account service | **Off** until the signed remote config names it (`cloud.api`). Then the Discord sign-in goes through it, and it keeps your likes, the authors you follow and what you choose to show on your profile. The like and follower counts on the cards come from it too, without a sign-in | `config/app.json`, `gpui/crates/mm-core/src/catalog/social.rs` |

**A download proxy, if you set one.** Settings has a field for an HTTP or HTTPS proxy, empty by
default. When it is set, the catalog, the fingerprint map, mod archives, the remote config, the
toolchain, the app's updates (installed and portable), the Discord sign-in, the item pictures, the
statistics and the reports go through it, so the proxy learns which of the hosts above the app
asks and when. What it carries is still HTTPS end to end, and catalog downloads are still checked
against the signed hashes, so it cannot change one unnoticed. The preview pictures and clips the
window shows do not use it: they are fetched directly (`gpui/app/src/previews.rs`).

The app never contacts Valve or Steam, and never touches your Steam account. It reads Steam's
own configuration files on disk to find where Dota is installed and which language it is set
to; nothing is written to them except the game's language setting, and only when you ask.

## The optional Discord sign-in

It exists for one reason: to put your name on a preset you share, so the person receiving it
knows who made it. Everything else works without it.

- The password is typed into **your own browser on discord.com**. The app never sees it.
- The token comes back in the URL fragment, which browsers do not send to a server.
- There is **no refresh token**, and the app does not want one. The token is used once to read
  your name and avatar and is then dropped. Nothing long-lived is stored, so there is nothing
  here for malware to lift later.
- What is kept in `settings.json` afterwards: your Discord id, username, and the avatar as a small embedded picture rather than a link back to Discord. Signing
  out deletes them.
- While the catalog's account service is on, the sign-in goes through it instead and keeps a
  session token: see *Likes and follows* below.

## Likes and follows

The catalog's own service keeps likes on mods and follows of their authors. It belongs to the
catalog's author, not to this project, and the app talks to it only once the signed remote config
names it, so a release is not needed to switch it on or off. While it is off the app draws no like
and no follow button and sends nothing.

When it is on:

- Signing in with Discord goes through that service. Your browser opens Discord there, Discord
  tells the service who you are, and the service hands the app its own session token through
  `127.0.0.1` on your computer. The app never sees a Discord token in this case.
- The token is kept in `cloud-session` in the app's folder, so a like does not need a new sign-in
  each time. Signing out deletes the file and ends the session on the service.
- The service stores your Discord id with each mod you liked and each author you follow, and when
  you did it. It publishes only the totals: how many liked a mod, how many follow an author. Who
  liked what is not shown to anybody.
- The app asks for the totals at most once a minute, and nothing about you goes with that request.
- Taking a like or a follow back deletes it on the service.

Community presets live on the same service. Looking at them and installing one needs no sign-in:
the list is public and nothing about you goes with it. Publishing and voting use the same session:

- A preset you publish is public with its name, your description and your Discord display name.
  The service keeps your Discord id with it, and with each vote, but shows neither.
- What is published is the preset's link code: catalog mods and looks from the game, never files.
- Taking your preset down deletes it with its votes. The catalog's moderators can hide a preset.
- The app keeps the last list in `community-presets.json`, so it is there offline.

## Your profile

With the catalog's account service on and a sign-in done, *Profile* in the app is a page of yours
that you choose what to show on. None of what follows is part of the anonymous usage statistics
above, and none of it goes up before you sign in.

- **Your choices.** Whether the page is public, which links and pinned mods it shows and which
  sections are on are saved to the catalog's account service (`d2pfx-api`) under your Discord id,
  like likes and follows. Others see the page only while you have made it public, and only what
  you left on.
- **The numbers.** While the page is public and its statistics section is on, the app sends two
  numbers to `report.dota2modmanager.com`: your hours with mods and how many catalog mods you
  have installed, with a random id this install made once (`profile-device` in the app's folder).
  They go under a random key made for your account that only you receive; the service shows it to
  nobody else. Others see the numbers only while that section is on. Turning the section off, or
  making the page private, takes them down from the Worker the next time the profile is opened.
- **The Halloween badge.** *Claim* sends the pumpkin key this install spent and the install's
  name to the account service, which checks them with the pumpkin service before it gives the
  badge. Without a key nothing is sent.
- **Badges.** What a badge says about you (a tier, an event, an award) is kept by the account
  service with your Discord id; the app only reads it.

The code is `gpui/crates/mm-core/src/owner/owner_account.rs`, `gpui/crates/mm-core/src/app/usage_stats.rs` and
`gpui/crates/mm-core/src/catalog/social.rs`.

## Your Discord status

While the app is open, it tells the Discord client on your own computer what to put on your
profile: the app's name, which tab you have open, how many mods are switched on, when the session
started, and a button that opens dota2modmanager.com. The app sends that over the local
connection Discord opens for games (a named pipe on Windows, a socket on Linux), not over the
internet. Discord then shows it to the people who can see your profile, the way it shows any game
you play. It is on unless you switch it off in Settings, and switching it off closes the
connection. The code is `gpui/crates/mm-core/src/app/discord_presence.rs`.

## Preset links

A shared preset link carries the preset after the `#` in the address. Browsers never send that
part to a server, so the page that opens the link on dota2modmanager.com does not learn which
mods anybody shared.

## Children

The app is not directed at children under 13.

## What is stored on your computer

All of it in `%APPDATA%\Dota 2 Mod Manager` on Windows, `~/.config/Dota 2 Mod Manager` on Linux.
Nothing leaves that folder unless you send it.

| File | What is in it |
|---|---|
| `settings.json` | Your preferences: game path, language, scale, theme, favourites, and the Discord name if you signed in |
| `manifest.json` | Which mods you installed and which presets you saved |
| `cloud-session` | The catalog service's session token, only while you are signed in to it (see *Likes and follows*) |
| `profile-device`, `profile-stats-pushed` | A random id for the profile numbers, and a mark that they are up (see *Your profile*) |
| `telemetry.json` | The random install number, and the function counts since the last daily send |
| `reports-sent.json` | The numbers of the problem reports you sent, with the secret that lets you delete each one |
| `crashes.json` | The app's last ten crashes: the error and where in its code, with your home folder taken out |
| `community-presets.json` | The last list of community presets |
| `downloads/` | The mod archives you downloaded, kept so a reinstall needs no network |
| `logs/` | What the app did, on your disk only |
| `catalog-cache/`, `icons/`, `fingerprints.json`, `download-counts.json` | Copies of public data, so the app works offline |

Uninstalling offers to remove this folder. Removing it by hand is enough on its own.

## What the app writes into the game

Not a privacy question, but people ask it here, so: the app puts `.vpk` files into Dota's own
mod folder and can put fonts and cursors in the game's folders with the originals backed up
first. **Safe mode**, on by default, means it touches none of Dota's own files. Turning it off
adds one line to `gameinfo_branchspecific.gi` and a signature to `dota.signatures`, both backed
up before the first edit and restored byte for byte when it goes back on.
[The whole picture](https://dota2modmanager.com/docs/safe/).

## The diagnostic report

**Settings → Diagnostics → Export report** writes a zip **to a location you choose**. Nothing is
uploaded. It holds your game path, the list of installed mods, your settings and the tail of the log — which is what somebody needs to answer a bug report, and
which is why you should look at it before sending it to anyone.

## Reporting a problem

*Report a problem* (the help menu, or Settings → Diagnostics) sends one zip to
`report.dota2modmanager.com`, a Cloudflare Worker this project runs, and only when you press
*Send*. Nothing is sent on its own.

- **What goes up.** What you typed, the screenshots you pasted or picked (scaled down, up to
  three), and the same report *Export report* saves: game path, installed mods, settings,
  the tail of the log. Your home folder is taken out of every path. If you are signed in
  with Discord and leave the box ticked, your Discord user name goes too, so somebody can answer
  you; your Discord ID never does.
- **What is kept, and where.** The zip in the project's Cloudflare R2 storage; a row in its
  database with the report's number, the date, the app version, the system, the language, the
  first words you wrote and the country Cloudflare places the request in. Not your IP: only a keyed
  hash of it, to limit how many reports one address can send a day. Reports are kept after a
  fix ships, because an old report is how a bug that comes back gets recognised.
- **Who reads it.** The project's maintainers. A short line about each new report (number,
  version, your first words) goes to a private channel of theirs.
- **Taking it back.** The app keeps each report's number and a secret only it has, in
  `reports-sent.json`. Under the form, *My reports* shows what became of each one and deletes it:
  the zip goes, and the row keeps no words of yours.
- **Switching it off.** It never runs unless you press it. The signed remote config can also turn
  it off (`report`), and the app then says to save the report as a file instead.
- **After a crash.** When the app itself crashed, the next start sends a short crash report on
  its own and a notice gives its number, with a button to add words to it. The short report holds
  `CRASH.json` (the error, the line of our code, the maker and version of the graphics driver, how
  long the app had been up and the computer asleep, whether the window was on the screen and whether
  Dota was running), `facts.json` (the day's statistics without
  the install number and the function counts, so a crash is not tied to your pings: version,
  system, language, which catalog mods are on) and
  the last 50 lines of the app's log with every full path and the names of your own mods replaced
  by `<path>` and `<own mod>`. No game path, no settings, no screenshots. It is on by
  default; *Crash reports without asking* in Settings → Privacy switches it off, and then the app
  asks after a crash and its button sends the full report instead. The statistics count crashes as
  a number (`crash:app`), with no text.

The code: `gpui/crates/mm-core/src/owner/owner_report.rs`, `gpui/crates/mm-core/src/app/crash_log.rs`, `gpui/app/src/pages/report.rs`, and the service's
[worker.mjs](https://github.com/dota2modmanager/dota2-mod-manager/blob/main/tools/ops/report-worker/worker.mjs), kept on the main branch.

## The website

[dota2modmanager.com](https://dota2modmanager.com) is a static site on Cloudflare Pages with no
analytics, no tag manager and no cookies. Fonts, styles and scripts are served from the site
itself. Cloudflare keeps request logs the way any host does; nothing beyond that is collected,
and there is nothing on the site that could identify a visitor to us.

The catalog pages read the download numbers from the same counter the app uses
(`d2pfx-counter.hrdqfck.workers.dev`, see *The download counter*). Your browser asks it for the
list of counts and sends nothing else; the counter sees that request the way any host does. The
site never counts a visit or a download into it.

## Writing to hello@ or security@

Both addresses are Cloudflare Email Routing, and a letter to either is handled in two steps, in
this order. It is forwarded whole to the maintainer's own mailbox, so nothing is lost or
rewritten on the way. Then a line about it is posted to a private channel the maintainer reads,
so it is seen the same day rather than in a week. A letter that passes neither SPF nor DKIM is
refused instead: it is not forwarded and no line is posted.

That line carries the headers and nothing else: who it is from, who it was addressed to, the
subject, the size, and whether SPF and DKIM passed. Not the body, not attachments. The code is
`tools/email-worker/worker.js` in this repository, which is the whole of it.

The letter itself is in a Gmail mailbox after that, and Google's terms apply to it the way they
apply to any mail sent to any Gmail address. If that matters for what you are writing, say so and
ask for another way to continue.

## Changes

This file changes when the app does. Its history is in this repository, so what it said on any
date is a matter of record rather than of memory.

Questions: [an issue](https://github.com/dota2modmanager/dota2-mod-manager/issues), or the
[Discord](https://discord.gg/PBvG8D9MxT). Security reports go through [SECURITY.md](SECURITY.md)
instead, privately.
