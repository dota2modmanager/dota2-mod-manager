/* One request to exactly this URL: no mirrors, through the user's proxy, bounded as a whole by a
 * timeout. For small calls to somebody else's service (the catalog's account service, the report
 * worker); main's Net::direct. A network failure throws; any HTTP status is an answer.
 */
import { downloadProxyFetchInit } from './download-proxy.ts';

/** What came back: the status, the Content-Type when there was one, the ETag when there was one, and the body. */
export interface DirectAnswer { status: number; type: string | null; etag?: string | null; body: Buffer }

/** A request's method, headers and body (a string or bytes), and its bound in milliseconds. */
export interface DirectRequest {
  method?: 'GET' | 'POST' | 'PUT' | 'DELETE';
  headers?: Record<string, string>;
  body?: string | Uint8Array;
  timeoutMs?: number;
}

/**
 * The call, and its whole answer.
 * @param url where it goes, as is
 * @param req the method (GET), the headers, the body and the bound (15 s)
 */
export async function direct(url: string, { method = 'GET', headers = {}, body, timeoutMs = 15_000 }: DirectRequest = {}): Promise<DirectAnswer> {
  const res = await fetch(url, {
    method, headers, body: body as RequestInit['body'], redirect: 'follow',
    signal: AbortSignal.timeout(timeoutMs), ...downloadProxyFetchInit(),
  } as RequestInit);
  return { status: res.status, type: res.headers.get('content-type'), etag: res.headers.get('etag'), body: Buffer.from(await res.arrayBuffer()) };
}

/** A body as JSON, or null when it is not. */
export function jsonOf(body: Buffer): unknown {
  try { return JSON.parse(body.toString('utf8')); } catch { return null; }
}
