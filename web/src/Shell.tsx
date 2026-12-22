import { useEffect, useRef } from 'react';
import type { ReactNode } from 'react';
import { focusOf } from './campaign.ts';
import type { Campaign } from './campaign.ts';
import { MapView } from './relief.ts';
import { link } from './route.ts';

export type Section = 'games' | 'leaderboard' | 'tournaments' | 'players';

const SECTIONS: { id: Section; label: string; href: string }[] = [
  { id: 'games', label: 'Games', href: link.games },
  { id: 'leaderboard', label: 'Leaderboard', href: link.leaderboard },
  { id: 'tournaments', label: 'Tournaments', href: link.tournaments },
  { id: 'players', label: 'Players', href: link.players },
];

export function SiteHeader({ current }: { current: Section }) {
  return (
    <header className="site-header">
      <span className="site-name">Campaign for North Africa</span>
      <nav aria-label="Main">
        {SECTIONS.map((s) => (
          <a key={s.id} href={s.href} aria-current={s.id === current ? 'page' : undefined}>
            {s.label}
          </a>
        ))}
      </nav>
    </header>
  );
}

export interface Framing {
  cx: number;
  cy: number;
  z: number;
  /** Map units; the units nearest the front when left out. */
  at?: { x: number; y: number };
}

/** A still map of one week, framed to suit the space it is given. */
export function MapStill({
  campaign,
  week,
  label,
  framing,
}: {
  campaign: Campaign | null;
  week: number;
  label: string;
  framing: (width: number, narrow: boolean) => Framing;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const frame = useRef(framing);
  frame.current = framing;
  useEffect(() => {
    const el = canvas.current;
    if (!el || !campaign) return undefined;
    const view = new MapView(el);
    const draw = (): void => {
      const width = el.clientWidth;
      const f = frame.current(width, width < 820);
      const at = f.at ?? focusOf(campaign.frames[Math.min(week, campaign.frames.length - 1)]);
      Object.assign(view, { cx: f.cx, cy: f.cy, z: f.z, x: at.x, y: at.y, week });
      view.draw(campaign);
    };
    const observer = new ResizeObserver(draw);
    observer.observe(el);
    void document.fonts?.load('650 15px Archivo').then(draw);
    return () => observer.disconnect();
  }, [campaign, week]);
  return <canvas ref={canvas} role="img" aria-label={label} className="map-fill" />;
}

export function Notice({ children }: { children: ReactNode }) {
  return (
    <p className="notice" role="alert">
      {children}
    </p>
  );
}
