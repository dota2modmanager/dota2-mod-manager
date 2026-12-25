/**
 * /downloads.json - the number of the README's badge. shields.io can add up all files of a
 * release or one of them, and neither is how many times the program was downloaded.
 */
import type { APIRoute } from 'astro';
import { downloadsBadge } from '../lib/downloads.ts';
import { siteStats } from '../lib/stats.ts';

export const GET: APIRoute = async () => {
  const { downloads, live } = await siteStats();
  return new Response(JSON.stringify(downloadsBadge(downloads, live)), { headers: { 'Content-Type': 'application/json' } });
};
