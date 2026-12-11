/**
 * The way into the gift game (pages/gift.astro), in the header and the footer, while the winter
 * event is in season. The links are built hidden on every page and shown here by the calendar
 * (scripts/look.ts), so a build made before the event does not advertise it early and one made
 * during it does not keep it after - the same eventToday logic the app's event tab lives by.
 */
import { lookNow } from './look';

export function mountGiftLink(): void {
  if (lookNow() !== 'winter') return;
  for (const a of document.querySelectorAll<HTMLAnchorElement>('[data-gift-link]')) a.hidden = false;
}
