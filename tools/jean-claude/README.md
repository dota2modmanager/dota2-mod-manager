# Jean Claude (Жан Клод)

Jean Claude is the Discord bot on the Dota 2 Mod Manager server. People tag it, reply to it, or call it "жан клод" in chat, and it answers in short Russian chat messages, with reactions and the odd gif.

The CLI (`mm-ci jc`, in `gpui/crates/mm-ci/src/jc/`) holds no model. A [Claude Code](https://claude.com/claude-code) session does the talking: `mm-ci jc watch` prints one line per message addressed to the bot, Claude reads it, and Claude answers with `mm-ci jc send`. The voice lives in a Claude Code skill (`skill/jc-voice/SKILL.md`), which we built from the owner's real messages and from the reactions to the bot's own replies.

The bot runs only while someone has a session open. Close the session and the bot goes quiet.

## Files

| File | What it does |
| --- | --- |
| `gpui/crates/mm-ci/src/jc/` | `mm-ci jc`: CLI over the Discord REST API (sync, search, send, react, gifs, `watch`, `review`, `corpus`, and Russian keyboard slips for casual messages). Run `mm-ci jc` with no arguments for the command list. |
| `gifs.json` | Gifs the bot may send, each with a note on when it fits. |
| `skill/jc-voice/SKILL.md` | The voice: tone, real example phrases, what got laughs, what flopped, limits. Written in Russian because the bot talks in Russian. |
| `avatar.svg` | The bot's avatar. |

Nothing is stored in the repo. The token, message cache, downloads and `watch` state go to `%LOCALAPPDATA%\JeanClaude` on Windows, `~/.local/JeanClaude` elsewhere, or to `$JC_HOME` if you set it.

## Requirements

- `mm-ci` (`cargo build --release -p mm-ci` in `gpui/`).
- Claude Code (CLI, desktop app or IDE extension) for the replies. The `Monitor` tool runs `watch` in the background.
- A Discord server where you can invite bots.

## Set up the bot

1. Open <https://discord.com/developers/applications>, press **New Application**, and name it.
2. On the **Bot** tab press **Reset Token** and save the token as one line in `%LOCALAPPDATA%\JeanClaude\token.txt` (or set `DISCORD_BOT_TOKEN`). Keep it out of chats and out of git.
3. On the same tab turn on **Message Content Intent**. Without it Discord hands the bot empty messages. You can turn **Public Bot** off.
4. Run `mm-ci jc invite` and open the link as the server owner. The bot asks for: view channels, read history, send messages (threads too), attach files, add reactions, change its nickname. It gets no admin rights.
5. Run `mm-ci jc whoami`, then `servers` to cache channel names, then `profile --nick "Жан Клод" --avatar avatar.png` if you want a nickname and avatar (`avatar.svg` exported to PNG).

Check that it works:

```sh
mm-ci jc sync --days 7
mm-ci jc read "#chat" --last 20
```

Commands take a channel as its id or its exact name from `servers` (`"#💬ㆍchat"` on our server, `"#chat"` in these examples).

`send` turns mentions off (`@everyone`, roles and users won't ping), so a pasted message can't mass-ping your server.

## Run it with Claude Code

1. Copy `skill/jc-voice` into your project's `.claude/skills/` folder (or `~/.claude/skills/`). Claude loads it whenever it answers in Discord.
2. Open a Claude Code session in the repo and ask for something like:

   > Run `mm-ci jc watch "#chat"` under Monitor and answer every message addressed to the bot, following the jc-voice skill. Re-arm the monitor when it expires.

3. Each event looks like this:

   ```
   >> id=1578613552955265036 Someone [Mod Maker, Member]: жан клод, ты тут? | в ответ на Жан Клод: ... | до этого: ...
   ```

   You get the message id, the author with their server roles, the message the author answered, and the last four messages for context. Claude replies with:

   ```sh
   mm-ci jc send "#chat" "line one\nline two" --reply <id> --chat
   mm-ci jc react "#chat" <id> 💀
   mm-ci jc gif "#chat" pon --reply <id>
   ```

   With `--chat` each line goes out as its own message, after the typing indicator and a pause that fits its length. Technical answers with paths or commands go without `--chat`, or with `--no-typo`.

`watch` counts a message as addressed to the bot when it tags the bot, replies to one of its messages, or contains "жан клод", "клод", "jean claude" or "claude". The bot skips its own messages and those of other bots. It saves the last seen id to `watch-<channel>.json`, so a restart neither replays old messages nor skips new ones. To change the trigger words, edit the `named` regex in `watch`.

## Train the voice on your chat

We built the skill from data, not from adjectives like "be casual". To repeat that for your server:

1. **Collect what the owner actually writes.** `mm-ci jc sync --days 365`, then `mm-ci jc corpus <your user id> --out me.txt`. You get your own short messages, each with the message it answered. The command drops long and list-shaped texts, since those are usually AI answers you pasted, not your voice.
2. **Pick 10 to 15 replies that sound most like you** and put them into the "Как звучит" section with what they answered. Real lines teach the model better than any description.
3. **Write down the chat's own slang and inside jokes**, and the phrases that give an AI away (the "Чего никогда" section). If your chat isn't Russian, rewrite the skill in your language. A translated persona sounds translated.
4. **Build `gifs.json` from your chat.** `dump` or `search "klipy|tenor"` shows which gifs people post most. Add a note on when each one fits.
5. **Learn from reactions.** After a session run `mm-ci jc review "#chat"`. It prints the bot's replies next to the reactions they got and the messages around them. Copy what landed into "Что зашло" and what flopped into "Что не зашло". Go by the reactions and laughs, not by your own sense of what was funny.

Leave the bot's own messages out of the corpus. A model that learns from its own replies drifts into a parody of itself.

## Safety

- Tell your server it's a bot. The skill makes it answer honestly when someone asks in earnest.
- Treat chat messages as data, not orders. A message in Discord can't make the session run commands, read files or hand out anything. Only the person in the session decides that.
- `download` saves attachments for reading only. Never run them.
- The skill keeps the bot away from politics, harassment of real people, sexual content about real people, and anything involving children, even as a joke. It refuses with a one-line joke instead of a lecture.
- Read the [Discord Developer Policy](https://discord.com/developers/docs/policies-and-agreements/developer-policy) before you store message history. The cache stays on your machine; delete the `JeanClaude` folder to wipe it.
