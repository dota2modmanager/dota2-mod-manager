// Sign in with Discord, without a server of our own.
//
// Discord's authorization-code flow needs the client secret on the token exchange, and a
// secret cannot live in an app that ships to users — that flow needs a backend. Discord
// still supports the implicit grant, which hands the access token straight to the redirect,
// so a desktop app can identify a user with nothing but a public client id. That is what
// this does.
//
// What that buys and what it costs, plainly:
//  - the password is only ever typed into the user's own browser on discord.com; the app
//    never sees credentials, and there is no secret in the build to steal;
//  - the token arrives in the URL *fragment*, which browsers do not send to the server, so
//    the loopback page has to hand it back to us with a fetch;
//  - there is no refresh token, and we don't want one: the token is used once to read the
//    account name and is then dropped on the floor. Nothing long-lived is stored, so there
//    is nothing here for malware to lift later.
//  - the identity this produces is trusted by THIS app only. A nickname written into a
//    shared preset is just text; proving who made a preset needs a server that verifies
//    the token with Discord, and that comes with the community catalog.
import crypto from 'node:crypto';
import { t } from './i18n.ts';
import { electron } from './electron.ts';
import { awaitToken, pictureDataUri, PORT, REDIRECT_URI } from './discord-loopback.ts';

export { PORT, REDIRECT_URI };

/** Who signed in: the Discord account's id, the name it shows, and its avatar as a data URI. */
interface DiscordUser { id: string; username: string; avatar: string | null }

// Public by design in OAuth2 — it identifies the app, it is not a secret, and it ships in
// every OAuth request anyway. The client SECRET is a different thing and is never needed
// here: the implicit grant doesn't use one, so none exists in this repo.
// REDIRECT_URI (src/discord-loopback.ts) must be listed verbatim under OAuth2 -> Redirects for this app.
export const CLIENT_ID = '1529830456697163867';

/** Whether this build carries an application id to sign in with. */
export function isConfigured(): boolean { return !!CLIENT_ID; }

// Discord's avatar CDN isn't in the renderer's CSP, and shouldn't be: the picture is kept as a
// data URI, so the UI never talks to Discord at all.
const avatarDataUri = (user: { id: string; avatar?: string | null }) =>
  (user.avatar ? pictureDataUri(`https://cdn.discordapp.com/avatars/${user.id}/${user.avatar}.png?size=64`) : Promise.resolve(null));

/**
 * Opens the system browser, waits for the redirect, and returns who signed in.
 * @returns {Promise<{id: string, username: string, avatar: string|null}>}
 */
export async function signIn(): Promise<DiscordUser> {
  if (!isConfigured()) throw new Error(t('Вход через Discord пока не настроен в этой сборке'));
  const state = crypto.randomBytes(16).toString('hex');
  const authUrl = 'https://discord.com/oauth2/authorize?' + new URLSearchParams({
    response_type: 'token',
    client_id: CLIENT_ID,
    redirect_uri: REDIRECT_URI,
    scope: 'identify',            // name and avatar, nothing else: no email, no servers
    state,
    prompt: 'consent',
  });

  const pending = awaitToken(state);
  await electron().shell.openExternal(authUrl);
  const token = await pending;

  const res = await fetch('https://discord.com/api/v10/users/@me', { headers: { authorization: `Bearer ${token}` } });
  if (!res.ok) throw new Error(t('Discord не отдал профиль (HTTP {0})', res.status));
  const user = await res.json() as { id: string; avatar?: string | null; global_name?: string | null; username?: string };
  // the token has done its one job; it is never written to disk
  return {
    id: String(user.id),
    username: String(user.global_name || user.username || '').slice(0, 80),
    avatar: await avatarDataUri(user),
  };
}

