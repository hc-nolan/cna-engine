// Pages live in the URL hash, so they can be linked, reloaded and stepped back through.
import { useSyncExternalStore } from 'react';

export type Route =
  | { page: 'games' }
  | { page: 'live'; id: number }
  | { page: 'replay'; file: string }
  | { page: 'report'; file: string }
  | { page: 'leaderboard' }
  | { page: 'tournaments'; id: string | null }
  | { page: 'new-tournament' }
  | { page: 'players' }
  | { page: 'setup' };

export function parseRoute(hash: string): Route {
  const [page = '', ...rest] = hash.replace(/^#\/?/, '').split('/');
  let arg = rest.join('/');
  try {
    arg = decodeURIComponent(arg);
  } catch {
    // A stray percent sign: take the address as written.
  }
  if (page === 'live' && /^\d+$/.test(arg)) return { page, id: Number(arg) };
  if ((page === 'replay' || page === 'report') && arg) return { page, file: arg };
  if (page === 'tournaments') return arg === 'new' ? { page: 'new-tournament' } : { page, id: arg || null };
  if (page === 'leaderboard' || page === 'players' || page === 'setup') return { page };
  return { page: 'games' };
}

export const link = {
  games: '#/games',
  live: (id: number) => `#/live/${id}`,
  replay: (file: string) => `#/replay/${encodeURIComponent(file)}`,
  report: (file: string) => `#/report/${encodeURIComponent(file)}`,
  leaderboard: '#/leaderboard',
  tournaments: '#/tournaments',
  tournament: (id: number) => `#/tournaments/${id}`,
  newTournament: '#/tournaments/new',
  players: '#/players',
  setup: '#/setup',
};

export const go = (href: string): void => {
  window.location.hash = href;
};

const subscribe = (notify: () => void): (() => void) => {
  window.addEventListener('hashchange', notify);
  return () => window.removeEventListener('hashchange', notify);
};

export function useHash(): string {
  return useSyncExternalStore(subscribe, () => window.location.hash);
}
