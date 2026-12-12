/* A preview: a picture, a looping clip, a sound, or the category's icon when there is none.
 * The same four answers as mediaHtml() in ui/media.ts, drawn by React. A picture that fails asks
 * the mirror once, then gives up to the placeholder and counts towards the one warning.
 * Give it key={url}: a new address is a new picture, with its own retry. */
import { useState } from 'react';
import { isVideo, isAudio, firstSrc, spareSrc, mediaGaveUp, cardSrcset } from '../../ui/media.ts';

/** Pictures that have arrived once since the start. A card is drawn anew each time the scroll comes
 *  back to it (ModGrid.tsx), and its picture, which the browser still has, went through the
 *  spinner and the fade again. */
const arrived = new Set<string>();

interface Props {
  url: string | null;
  hoverPlay?: boolean;
  /** a window's picture plays on its own, loaded whole rather than from its first frame */
  autoplay?: boolean;
  fallbackIcon?: string;
  /** fetched with the page, not when it nears the screen: a picture decoded ahead (ui/decode-ahead.ts) */
  eager?: boolean;
  /** a card's picture: offered at the sizes a card needs (ui/media.ts cardSrcset) */
  responsive?: boolean;
}

export function Media({ url, hoverPlay = false, autoplay = false, fallbackIcon = 'image', eager = false, responsive = false }: Props) {
  const [src, setSrc] = useState(firstSrc(url));
  const [gaveUp, setGaveUp] = useState(false);
  const [known] = useState(() => !!src && arrived.has(src));

  if (!src || gaveUp) {
    return <div className="noimg"><span className="ms">{gaveUp ? 'image_not_supported' : fallbackIcon}</span></div>;
  }
  const failed = () => {
    const spare = spareSrc(src, url);
    if (spare) setSrc(spare);
    else { setGaveUp(true); mediaGaveUp(); }
  };
  if (isVideo(src)) {
    return (
      <video
        src={src} muted loop playsInline preload={autoplay ? 'auto' : 'metadata'} autoPlay={autoplay} data-owned="react"
        data-hoverplay={hoverPlay ? '1' : undefined}
        onMouseEnter={hoverPlay ? (e) => { e.currentTarget.play().catch(() => {}); } : undefined}
        onMouseLeave={hoverPlay ? (e) => e.currentTarget.pause() : undefined}
        onError={failed}
      />
    );
  }
  if (isAudio(src)) {
    return <div className="audio-wrap"><span className="ms audio-icon">graphic_eq</span><audio src={src} controls preload="none" /></div>;
  }
  // A card's picture at the size the card needs, and only for the first address: one that failed
  // goes to the mirror whole, and a srcset left on it would keep asking the address that failed.
  // sizes="auto" (the card's own laid-out width) works with loading="lazy" alone.
  const zoom = Number(document.documentElement.style.getPropertyValue('--content-zoom')) || 1;
  const set = responsive && !eager && src === firstSrc(url) ? cardSrcset(url, zoom) : null;
  // marked on arrival, so the card shows a spinner until then and fades the picture in (catalog.css)
  return <img decoding="async" loading={eager ? 'eager' : 'lazy'} sizes={set ? 'auto' : undefined} srcSet={set ?? undefined} src={src} alt="" data-owned="react" data-ready={known ? '1' : undefined} onError={failed}
    onLoad={(e) => { e.currentTarget.dataset.ready = '1'; arrived.add(src); }} />;
}
