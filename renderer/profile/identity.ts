/* Who the signed-in person is as an author, worked out without the DOM (test/profile-identity.test.ts).
 *
 * Only the author names the person confirmed on the account service (settings.account.authors) are
 * theirs. The account's own name proves nothing: without a confirmed author there are no own mods,
 * no publication history and no own chip. Every place that decides "this is mine" asks here. */

export interface AccountNames { username?: string | null; authors?: string[] | null }

const same = (a: string, b: string): boolean => a.trim().toLowerCase() === b.trim().toLowerCase();

/** The confirmed author names; none without an account or before one is confirmed. */
export function myAuthors(account: AccountNames | null | undefined): string[] {
  return (account?.authors || []).filter((a) => typeof a === 'string' && a.trim());
}

/** Whether a name is one of the person's own author names. */
export const isMyAuthor = (account: AccountNames | null | undefined, name: string): boolean =>
  !!name.trim() && myAuthors(account).some((a) => same(a, name));

/** True once at least one author name is confirmed (not the name match). */
export const hasConfirmed = (account: AccountNames | null | undefined): boolean => myAuthors(account).length > 0;
