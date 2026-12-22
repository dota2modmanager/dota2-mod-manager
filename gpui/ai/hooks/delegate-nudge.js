/* PreToolUse hook: reminds the main session to hand routine work to the subagents in
   .claude/agents at the moment it starts doing that work itself. A rule in CLAUDE.md alone is
   forgotten in long sessions; a hook fires on the act.

   - Main session only: the hook input carries `agent_id` inside a subagent, so the subagents run
     their own checks without nudges.
   - Never blocks a command, only adds a line of context to the conversation.
   - Wiring: hooks/settings.example.json. */
'use strict';
let input = {};
try { input = JSON.parse(require('fs').readFileSync(0, 'utf8') || '{}'); } catch { process.exit(0); }
if (input.agent_id) process.exit(0);
const cmd = String((input.tool_input || {}).command || '');
const say = (text) => {
  process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext: text } }));
  process.exit(0);
};
if (/cargo\s+(test|clippy)\b/.test(cmd)) {
  say('Delegation: a check loop belongs to the `checker` agent, which returns at most 8 lines. Run it here only as a one-off final check.');
}
if (/gh\s+run\s+view[^|;&]*--log|gh\s+pr\s+diff|items_game|\.log\b/.test(cmd)) {
  say('Delegation: heavy reading belongs to the `scout` agent. Ask it for a summary of at most 30 lines instead of pulling the raw output here.');
}
process.exit(0);
