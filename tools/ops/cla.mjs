#!/usr/bin/env node
/**
 * The contributor licence agreement (docs/CLA.md): who signed it, and whether a pull request may
 * merge.
 *
 * GitHub turns pull_request_target off on public repositories, and the usual CLA bots need it to
 * comment on a fork's pull request with a token that can write. This script splits the work so
 * nothing with a write token ever runs on a pull request:
 *
 *   check   on pull_request, read-only: every commit author has signed, or the check fails and
 *           names who has not.
 *   sign    on issue_comment, from main: a comment with the exact sentence, on a pull request or
 *           on the pinned signing issue, adds its author to signatures/cla.json on the
 *           cla-signatures branch and runs the pull request's check again.
 *   remind  on workflow_run, from main: a failed check leaves one comment on the pull request
 *           that says how to sign.
 *
 * Usage: GITHUB_TOKEN=... GITHUB_REPOSITORY=owner/name GITHUB_EVENT_PATH=... node tools/ops/cla.mjs <check|sign|remind|backfill>
 */
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

export const SENTENCE = 'I have read the CLA Document and I hereby sign the CLA';
export const SIGNING_ISSUE = 1026;
export const BRANCH = 'cla-signatures';
export const FILE = 'signatures/cla.json';
// TheFleece owns the copyright he writes; the bots write nothing anybody could own.
export const ALLOWED = new Set(['TheFleece', 'dependabot[bot]', 'github-actions[bot]']);
const MARK = '<!-- cla-reminder -->';
const DOC = 'https://github.com/dota2modmanager/dota2-mod-manager/blob/main/docs/CLA.md';

const repo = process.env.GITHUB_REPOSITORY;
const token = process.env.GITHUB_TOKEN;

async function api(method, url, body) {
  const res = await fetch(`https://api.github.com/repos/${repo}${url}`, {
    method,
    headers: {
      authorization: `Bearer ${token}`,
      accept: 'application/vnd.github+json',
      'x-github-api-version': '2022-11-28',
      ...(body ? { 'content-type': 'application/json' } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (res.status === 404 && method === 'GET') return null;
  if (!res.ok) throw new Error(`${method} ${url}: ${res.status} ${await res.text()}`);
  return res.status === 204 ? null : res.json();
}

/** The comment is a signature only if it is the sentence and nothing else. */
export function isSignature(body) {
  return typeof body === 'string' && body.trim() === SENTENCE;
}

/**
 * Who still has to sign: commit authors without a GitHub account are listed by their git name,
 * because nobody can sign for an address.
 */
export function unsigned(commits, signed) {
  const ids = new Set(signed.map((s) => s.id));
  const missing = new Set();
  for (const c of commits) {
    const a = c.author;
    if (!a) missing.add(`${c.commit?.author?.name || 'unknown'} (no GitHub account on this commit's email)`);
    else if (!ALLOWED.has(a.login) && !ids.has(a.id)) missing.add(`@${a.login}`);
  }
  return [...missing];
}

async function readSignatures() {
  const file = await api('GET', `/contents/${FILE}?ref=${BRANCH}`);
  if (!file) return { sha: null, list: [] };
  const json = JSON.parse(Buffer.from(file.content, 'base64').toString('utf8'));
  return { sha: file.sha, list: json.signedContributors || [] };
}

async function prCommits(number) {
  const all = [];
  for (let page = 1; ; page++) {
    const batch = await api('GET', `/pulls/${number}/commits?per_page=100&page=${page}`);
    all.push(...batch);
    if (batch.length < 100) return all;
  }
}

async function check(event) {
  const pr = event.pull_request;
  const { list } = await readSignatures();
  const missing = unsigned(await prCommits(pr.number), list);
  if (!missing.length) return console.log('Every author of this pull request has signed the CLA.');
  for (const m of missing) console.log(`::error::${m} has not signed the CLA`);
  console.log(`Read ${DOC} and post this comment on the pull request:\n${SENTENCE}`);
  process.exitCode = 1;
}

async function sign(event) {
  const { comment, issue } = event;
  if (!isSignature(comment.body)) return;
  if (!issue.pull_request && issue.number !== SIGNING_ISSUE) return;
  if (await record(comment, issue.number, event.repository.id)) {
    await api('POST', `/issues/${issue.number}/comments`, { body: `@${comment.user.login} signed the CLA. Thank you.` });
  }
  if (issue.pull_request) await rerun(issue.number);
}

/** Every signature on the signing issue, for comments posted before the signing workflow ran. */
async function backfill(event) {
  for (let page = 1; ; page++) {
    const batch = await api('GET', `/issues/${SIGNING_ISSUE}/comments?per_page=100&page=${page}`);
    for (const c of batch) {
      if (isSignature(c.body) && (await record(c, SIGNING_ISSUE, event.repository.id))) console.log(`recorded @${c.user.login}`);
    }
    if (batch.length < 100) return;
  }
}

/** Adds the comment's author to the signatures; false when they were there already. */
async function record(comment, number, repoId) {
  const user = comment.user;
  // a retry after a conflict reads the file again, so two people signing at once both land
  for (let attempt = 0; attempt < 3; attempt++) {
    const { sha, list } = await readSignatures();
    if (list.some((s) => s.id === user.id)) return false;
    list.push({
      name: user.login,
      id: user.id,
      comment_id: comment.id,
      created_at: comment.created_at,
      repoId,
      pullRequestNo: number,
    });
    const content = Buffer.from(`${JSON.stringify({ signedContributors: list }, null, 2)}\n`).toString('base64');
    try {
      await api('PUT', `/contents/${FILE}`, {
        message: `@${user.login} signed the CLA in #${number}`,
        content,
        branch: BRANCH,
        ...(sha ? { sha } : {}),
      });
      return true;
    } catch (e) {
      if (attempt === 2 || !/\b409\b/.test(e.message)) throw e;
    }
  }
  return false;
}

/** Runs the failed check of the pull request's newest commit again, now that a signature landed. */
async function rerun(number) {
  const pr = await api('GET', `/pulls/${number}`);
  const runs = await api('GET', `/actions/workflows/cla.yml/runs?event=pull_request&head_sha=${pr.head.sha}&per_page=5`);
  const last = runs.workflow_runs[0];
  if (last && last.conclusion === 'failure') await api('POST', `/actions/runs/${last.id}/rerun`);
}

async function remind(event) {
  const run = event.workflow_run;
  if (run.event !== 'pull_request' || run.conclusion !== 'failure') return;
  // GitHub leaves pull_requests empty for a run from a fork, so find it by the commit it checked
  let prs = run.pull_requests;
  if (!prs.length) {
    const open = await api('GET', '/pulls?state=open&per_page=100');
    prs = open.filter((p) => p.head.sha === run.head_sha);
  }
  for (const pr of prs) {
    const comments = await api('GET', `/issues/${pr.number}/comments?per_page=100`);
    if (comments.some((c) => c.body.includes(MARK))) continue;
    const { list } = await readSignatures();
    const missing = unsigned(await prCommits(pr.number), list);
    if (!missing.length) continue;
    await api('POST', `/issues/${pr.number}/comments`, {
      body: `${MARK}\nThank you for the pull request. Before it can merge, ${missing.join(', ')} need to sign the [Contributor Licence Agreement](${DOC}). You keep your copyright; the agreement lets the maintainers take down stolen and repacked copies of your code. To sign, post this comment here:\n\n\`\`\`\n${SENTENCE}\n\`\`\`\n\nOne signature covers all your contributions, earlier and later.`,
    });
  }
}

const commands = { check, sign, remind, backfill };
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const command = commands[process.argv[2]];
  if (!command) {
    console.error('usage: cla.mjs <check|sign|remind|backfill>');
    process.exit(2);
  }
  const event = JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH, 'utf8'));
  command(event).catch((e) => {
    console.error(e.message);
    process.exit(1);
  });
}
