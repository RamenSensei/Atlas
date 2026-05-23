# Atlas-MARS UI

The user-facing dashboard for Atlas-MARS — a polyglot trading and AI research
platform. This package is a Vite + React + TypeScript single-page app that
consumes the Go control-plane REST API at `http://localhost:9091`.

The visual language is deliberately neutral: a monochrome surface, sparing
red/green for up/down, and a strict typography hierarchy. The aesthetic
references Linear's app sidebar, Vercel's dashboard cards, Bloomberg's data
density, and Stripe's tables, distilled into pure black-and-white.

## Quick start

```bash
cd ui
npm install
npm run dev      # http://localhost:5173, proxies /api -> :9091
```

When the control-plane is not running every page degrades to a clear empty
state with a hint to run `make dev` from the repo root.

## Scripts

| Script | Purpose |
| --- | --- |
| `npm run dev` | Vite dev server on `:5173`. Proxies `/api`, `/healthz`, `/ws` to `:9091`. |
| `npm run build` | Type-check and produce a production bundle in `dist/`. |
| `npm run preview` | Serve the production bundle locally on `:5173`. |
| `npm run typecheck` | TypeScript-only check, no emit. |

In production the control-plane serves `dist/` at `/`, so any unmatched route
falls through to `index.html` and client-side routing keeps working on refresh.

## Stack

- **Vite 5** + **React 18** (StrictMode) + **TypeScript** (strict)
- **Tailwind CSS 3.4** with a `class` dark-mode strategy
- **Radix UI** primitives: Dialog, Tabs, Tooltip, Toast, Select, Switch,
  Slider, Slot, Label
- **TanStack Query v5** for data fetching, polling, and cache invalidation
- **react-router-dom v6**, code-split per page via `React.lazy`
- **Recharts** for sparklines, bonding curves, regret history, etc.
- **lucide-react** for icons (sparingly)
- **@fontsource** for fully self-hosted Inter, Inter Tight, and JetBrains Mono

## Project layout

```
ui/
├── index.html            # also applies dark mode before paint (no FOUC)
├── public/               # static assets
├── src/
│   ├── main.tsx          # React entry point
│   ├── App.tsx           # router + providers
│   ├── index.css         # Tailwind directives, CSS custom properties
│   ├── lib/
│   │   ├── cn.ts         # clsx + tailwind-merge helper
│   │   ├── api.ts        # typed fetch wrappers, mirrors docs/api-contract.md
│   │   ├── types.ts      # mirrored API types
│   │   ├── format.ts     # money/qty/percent/byte/duration formatters
│   │   └── hooks/        # useDarkMode, useDocumentTitle
│   ├── components/
│   │   ├── layout/       # Shell, Sidebar, TopBar
│   │   ├── ui/           # primitive UI: button, card, input, select, …
│   │   └── domain/       # KillSwitchBadge, BookLadder, OrderForm, …
│   └── pages/            # one file per route, lazy-loaded
└── vite.config.ts        # proxies /api → :9091; chunk splitting
```

## Pages

- **Dashboard** — four metric cards with sparklines, a live activity feed, a
  risk-posture card, and a system-health card.
- **Trading** — three-column layout with order book ladder, order entry, and
  recent fills / your orders tabs.
- **Risk** — large kill-switch card with audit fields, pre-trade rules table,
  recent rejections.
- **Replay** — pick a log, replay it, see checksum / events / duration.
- **AMM** — V2 constant-product, V3 concentrated liquidity, LP impermanent-loss.
- **MEV** — arbitrage, sandwich, and CoW-style batch auctions.
- **Games** — regret matching (matching pennies), PSRO tournament sample,
  Cournot N-player curve.
- **Copilot** — query the four-agent committee, view structured transcript,
  pending-approval queue.
- **About** — hero, system diagram, stack, references.

## Conventions

- **Dark mode**: `class="dark"` on `<html>`. The initial value is applied by
  an inline script in `index.html` to avoid FOUC. Toggle is persisted in
  `localStorage` under `atlas:theme`.
- **Color use**: only green-500 (up / live) and red-500 (down / loss) accents,
  used sparingly. No purple, no rainbow gradients.
- **Numbers**: tabular nums everywhere; JetBrains Mono for price/qty data.
- **Errors**: every fetch surfaces a friendly toast on failure and a clear
  empty state. Network failures specifically suggest running `make dev`.
- **Accessibility**: keyboard-navigable, focus rings via `focus-visible`,
  reduced-motion respected globally.

## License

MIT OR Apache-2.0 at your option, matching the parent project.
