/** What counts as a download of the program, for the pages and for the README's badge. */

/** A file somebody runs or installs: not an update feed, a block map, a signature or a checksum. */
export function isBuild(name: string): boolean {
  return /\.(exe|appimage|deb|rpm|dmg)$/i.test(name);
}

type Release = { assets?: { name?: string; download_count?: number }[] };

/** Every build of every release added up. */
export function buildDownloads(releases: Release[]): number {
  return releases
    .flatMap((r) => r.assets ?? [])
    .filter((a) => isBuild(a.name ?? ''))
    .reduce((n, a) => n + (a.download_count ?? 0), 0);
}

/**
 * The badge as shields.io reads it (its "endpoint" badge). Without a fresh count it says so: the
 * committed fallback is far below the real number.
 */
export function downloadsBadge(downloads: number, live: boolean) {
  const short = new Intl.NumberFormat('en', { notation: 'compact', maximumSignificantDigits: 3 }).format(downloads);
  return { schemaVersion: 1, label: 'downloads', message: live ? short : 'on the site', cacheSeconds: 3600 };
}
