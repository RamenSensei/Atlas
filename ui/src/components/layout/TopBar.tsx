import * as React from 'react';
import { useLocation } from 'react-router-dom';
import { ExternalLink, Moon, Sun } from 'lucide-react';
import { useDarkMode } from '@/lib/hooks/useDarkMode';
import { Tooltip } from '@/components/ui/tooltip';
import { KillSwitchBadge } from '@/components/domain/KillSwitchBadge';
import { EnvironmentStatus } from '@/components/domain/EnvironmentStatus';
import { cn } from '@/lib/cn';

const TITLES: Record<string, { title: string; sub: string }> = {
  '/': { title: 'Dashboard', sub: 'Live system overview' },
  '/trading': { title: 'Trading', sub: 'Order book, order entry, fills' },
  '/risk': { title: 'Risk', sub: 'Kill switch and rule controls' },
  '/replay': { title: 'Replay', sub: 'Deterministic backtesting' },
  '/amm': { title: 'AMM', sub: 'Constant-product, concentrated liquidity, IL' },
  '/mev': { title: 'MEV', sub: 'Arbitrage, sandwich, batch auctions' },
  '/games': { title: 'Game theory', sub: 'Regret matching, PSRO, Cournot' },
  '/copilot': { title: 'Copilot', sub: 'LLM research committee' },
  '/about': { title: 'About', sub: 'Project overview' },
};

export function TopBar(): React.ReactElement {
  const { isDark, toggle } = useDarkMode();
  const { pathname } = useLocation();
  const meta = TITLES[pathname] ?? { title: 'Atlas-MARS', sub: '' };

  return (
    <header
      className={cn(
        'flex h-14 shrink-0 items-center justify-between gap-4 border-b border-neutral-200 px-4 sm:px-6',
        'dark:border-neutral-800',
      )}
    >
      <div className="flex min-w-0 items-baseline gap-3">
        <h1 className="display truncate text-[15px] font-semibold tracking-tight text-neutral-900 dark:text-neutral-100">
          {meta.title}
        </h1>
        {meta.sub ? (
          <span className="hidden truncate text-xs text-neutral-500 dark:text-neutral-400 sm:inline">
            · {meta.sub}
          </span>
        ) : null}
      </div>

      <div className="flex items-center gap-2">
        <EnvironmentStatus />
        <KillSwitchBadge />

        <Tooltip content="GitHub" side="bottom">
          <a
            href="https://github.com/"
            target="_blank"
            rel="noopener noreferrer"
            aria-label="Open project repository"
            className={cn(
              'inline-flex h-8 w-8 items-center justify-center rounded-md text-neutral-500 transition-colors duration-150',
              'hover:bg-neutral-100 hover:text-neutral-900 dark:text-neutral-400 dark:hover:bg-neutral-900 dark:hover:text-neutral-100',
            )}
          >
            <ExternalLink className="h-4 w-4" />
          </a>
        </Tooltip>

        <Tooltip content={isDark ? 'Switch to light mode' : 'Switch to dark mode'} side="bottom">
          <button
            type="button"
            onClick={toggle}
            data-testid="theme-toggle"
            aria-label="Toggle theme"
            aria-pressed={isDark}
            className={cn(
              'inline-flex h-8 w-8 items-center justify-center rounded-md text-neutral-500 transition-colors duration-150',
              'hover:bg-neutral-100 hover:text-neutral-900 dark:text-neutral-400 dark:hover:bg-neutral-900 dark:hover:text-neutral-100',
            )}
          >
            {isDark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </button>
        </Tooltip>
      </div>
    </header>
  );
}
