// -----------------------------------------------------------------------------
// Formatters. Deliberately conservative — every formatter must handle NaN /
// undefined / null safely and produce a hyphen rather than throwing.
// -----------------------------------------------------------------------------

const HYPHEN = '—'; // em dash, looks better than '-'

export function formatNumber(
  v: number | null | undefined,
  options: Intl.NumberFormatOptions = {},
): string {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return HYPHEN;
  // If the caller asks for significant digits, do not also impose a max-fraction-digits
  // default, otherwise some Intl implementations throw.
  const mergedOptions: Intl.NumberFormatOptions =
    options.maximumSignificantDigits != null || options.minimumSignificantDigits != null
      ? options
      : { maximumFractionDigits: 2, ...options };
  return new Intl.NumberFormat('en-US', mergedOptions).format(v);
}

/**
 * Money / price: precision based on magnitude. BTC-USD style prices: 2.
 * Stable pairs like USDC/USDT: 4. Tiny prices: 6.
 */
export function formatPrice(v: number | null | undefined, hint?: { symbol?: string }): string {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return HYPHEN;
  let digits = 2;
  if (hint?.symbol) {
    const sym = hint.symbol.toUpperCase();
    if (sym.includes('USDC') || sym.includes('USDT') || sym.includes('DAI')) digits = 4;
  }
  const abs = Math.abs(v);
  if (abs > 0 && abs < 0.01) digits = 6;
  else if (abs > 0 && abs < 1) digits = 4;
  return new Intl.NumberFormat('en-US', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(v);
}

export function formatQty(v: number | null | undefined): string {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return HYPHEN;
  return new Intl.NumberFormat('en-US', {
    minimumFractionDigits: 0,
    maximumFractionDigits: 4,
  }).format(v);
}

/** Percentage with sign, 2 decimals. e.g. "+1.23%" / "-4.56%". */
export function formatPct(
  v: number | null | undefined,
  opts: { signed?: boolean; digits?: number } = {},
): string {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return HYPHEN;
  const digits = opts.digits ?? 2;
  const formatted = new Intl.NumberFormat('en-US', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
    signDisplay: opts.signed === false ? 'auto' : 'exceptZero',
  }).format(v);
  return `${formatted}%`;
}

/** Basis points: 1 bp = 0.01%. */
export function formatBps(v: number | null | undefined, digits = 1): string {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return HYPHEN;
  return `${new Intl.NumberFormat('en-US', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(v)} bps`;
}

/** Compact integer ("1.2K", "3.4M"). Useful for large counters. */
export function formatCompact(v: number | null | undefined): string {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return HYPHEN;
  return new Intl.NumberFormat('en-US', {
    notation: 'compact',
    maximumFractionDigits: 1,
  }).format(v);
}

/** Bytes as human-readable. */
export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || Number.isNaN(bytes)) return HYPHEN;
  if (bytes === 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(Math.floor(Math.log(Math.abs(bytes)) / Math.log(1024)), units.length - 1);
  const value = bytes / Math.pow(1024, i);
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units[i]}`;
}

/** Microseconds with adaptive units (µs / ms / s). */
export function formatMicros(us: number | null | undefined): string {
  if (us == null || Number.isNaN(us) || !Number.isFinite(us)) return HYPHEN;
  if (us < 1000) return `${us.toFixed(0)} µs`; // µ
  if (us < 1_000_000) return `${(us / 1000).toFixed(2)} ms`;
  return `${(us / 1_000_000).toFixed(2)} s`;
}

/** Milliseconds with adaptive units. */
export function formatMillis(ms: number | null | undefined): string {
  if (ms == null || Number.isNaN(ms) || !Number.isFinite(ms)) return HYPHEN;
  if (ms < 1) return `${(ms * 1000).toFixed(0)} µs`;
  if (ms < 1000) return `${ms.toFixed(0)} ms`;
  return `${(ms / 1000).toFixed(2)} s`;
}

/** Relative time ("3s ago", "2m ago"). */
export function formatRelativeTime(ts: string | Date | null | undefined): string {
  if (ts == null) return HYPHEN;
  const date = typeof ts === 'string' ? new Date(ts) : ts;
  if (Number.isNaN(date.getTime())) return HYPHEN;
  const diff = (Date.now() - date.getTime()) / 1000;
  if (diff < 1) return 'now';
  if (diff < 60) return `${Math.floor(diff)}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

/** HH:MM:SS without TZ noise, for table rows. */
export function formatClock(ts: string | Date | null | undefined): string {
  if (ts == null) return HYPHEN;
  const date = typeof ts === 'string' ? new Date(ts) : ts;
  if (Number.isNaN(date.getTime())) return HYPHEN;
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  const ss = String(date.getSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

/** Full local timestamp. */
export function formatTimestamp(ts: string | Date | null | undefined): string {
  if (ts == null) return HYPHEN;
  const date = typeof ts === 'string' ? new Date(ts) : ts;
  if (Number.isNaN(date.getTime())) return HYPHEN;
  return new Intl.DateTimeFormat('en-US', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  }).format(date);
}

/** A short id ellipsis: "abcde1234567..." -> "abcde…4567" */
export function truncateId(s: string | null | undefined, head = 6, tail = 4): string {
  if (!s) return HYPHEN;
  if (s.length <= head + tail + 1) return s;
  return `${s.slice(0, head)}…${s.slice(-tail)}`;
}

/** Signed delta with green/red intent.  */
export function deltaSign(v: number | null | undefined): 'up' | 'down' | 'flat' {
  if (v == null || Number.isNaN(v) || !Number.isFinite(v)) return 'flat';
  if (v > 0) return 'up';
  if (v < 0) return 'down';
  return 'flat';
}
