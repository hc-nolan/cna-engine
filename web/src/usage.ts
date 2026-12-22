// What a player used: tokens, requests to its model, time and money.
import type { SeatUsage } from './types';

export const totalTokens = (u: SeatUsage): number => u.inputTokens + u.outputTokens;

/** "950", "41.2k" or "1.3M". */
export function shortCount(n: number): string {
  if (n < 1000) return String(Math.round(n));
  return n < 999_950 ? `${(n / 1000).toFixed(1)}k` : `${(n / 1e6).toFixed(1)}M`;
}

/** Tokens as counted; "at least" when the provider left some calls out. */
export function tokenText(u: SeatUsage): string {
  if (u.uncounted >= u.agentTurns) return 'unknown';
  return `${u.uncounted ? 'at least ' : ''}${shortCount(totalTokens(u))}`;
}

export function money(usd: number): string {
  if (usd === 0) return '$0';
  if (usd < 0.0001) return 'under $0.0001';
  if (usd < 0.01) return `$${usd.toFixed(4)}`;
  return `$${usd.toFixed(usd < 1 ? 3 : 2)}`;
}

/** The cost; "about" when it comes from list prices, "at least" when calls are missing from it. */
export function costText(u: SeatUsage): string {
  if (u.costUsd == null) return 'unknown';
  return `${u.uncounted ? 'at least ' : u.estimated ? 'about ' : ''}${money(u.costUsd)}`;
}

/** "48 s", "3 min 12 s" or "1 h 4 min". */
export function timeText(ms: number): string {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min ${s % 60} s`;
  return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
}
