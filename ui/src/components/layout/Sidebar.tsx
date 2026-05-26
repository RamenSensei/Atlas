import * as React from 'react';
import { NavLink } from 'react-router-dom';
import {
  Activity,
  AreaChart,
  Bot,
  Building2,
  CandlestickChart,
  Info,
  PanelLeftClose,
  PanelLeftOpen,
  Rewind,
  ScanSearch,
  ShieldAlert,
  Swords,
} from 'lucide-react';
import { cn } from '@/lib/cn';

interface NavItem {
  to: string;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  description?: string;
  end?: boolean;
}

const NAV_PRIMARY: NavItem[] = [
  { to: '/', label: 'Dashboard', icon: Activity, end: true },
  { to: '/trading', label: 'Trading', icon: CandlestickChart },
  { to: '/risk', label: 'Risk', icon: ShieldAlert },
  { to: '/replay', label: 'Replay', icon: Rewind },
];

const NAV_RESEARCH: NavItem[] = [
  { to: '/amm', label: 'AMM', icon: AreaChart },
  { to: '/mev', label: 'MEV', icon: ScanSearch },
  { to: '/games', label: 'Game theory', icon: Swords },
  { to: '/copilot', label: 'Copilot', icon: Bot },
];

const NAV_FOOTER: NavItem[] = [{ to: '/about', label: 'About', icon: Info }];

const STORAGE_KEY = 'atlas:sidebar-collapsed';

function readInitialCollapsed(): boolean {
  if (typeof localStorage === 'undefined') return false;
  return localStorage.getItem(STORAGE_KEY) === '1';
}

export function Sidebar(): React.ReactElement {
  const [collapsed, setCollapsed] = React.useState<boolean>(readInitialCollapsed);

  const toggle = React.useCallback(() => {
    setCollapsed((c) => {
      const next = !c;
      try {
        localStorage.setItem(STORAGE_KEY, next ? '1' : '0');
      } catch {
        /* no-op */
      }
      return next;
    });
  }, []);

  return (
    <aside
      className={cn(
        'relative hidden shrink-0 flex-col border-r border-neutral-200 bg-neutral-50/60 dark:border-neutral-800 dark:bg-neutral-950 md:flex',
        'transition-[width] duration-200 ease-out',
        collapsed ? 'w-[60px]' : 'w-[228px]',
      )}
      aria-label="Primary navigation"
    >
      {/* Brand */}
      <div
        className={cn(
          'flex h-14 shrink-0 items-center gap-2.5 border-b border-neutral-200 dark:border-neutral-800',
          collapsed ? 'justify-center px-2' : 'px-4',
        )}
      >
        <BrandMark />
        {!collapsed && (
          <div className="flex flex-col leading-none">
            <span className="display text-[15px] font-semibold tracking-tight">Atlas-MARS</span>
            <span className="text-[10px] font-medium uppercase tracking-[0.1em] text-neutral-500 dark:text-neutral-400">
              Research console
            </span>
          </div>
        )}
      </div>

      {/* Sections */}
      <nav className="flex flex-1 flex-col gap-6 overflow-y-auto px-2 py-4">
        <NavSection label="Operations" items={NAV_PRIMARY} collapsed={collapsed} />
        <NavSection label="Research" items={NAV_RESEARCH} collapsed={collapsed} />
      </nav>

      {/* Footer + collapse */}
      <div className="border-t border-neutral-200 px-2 py-2 dark:border-neutral-800">
        <NavSection items={NAV_FOOTER} collapsed={collapsed} />
        <button
          type="button"
          onClick={toggle}
          data-testid="sidebar-toggle"
          aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          aria-pressed={collapsed}
          className={cn(
            'mt-1 flex w-full items-center gap-2.5 rounded-md px-2.5 py-1.5 text-[13px] font-medium text-neutral-500 transition-colors duration-150 hover:bg-neutral-100 hover:text-neutral-900',
            'dark:text-neutral-500 dark:hover:bg-neutral-900 dark:hover:text-neutral-100',
            collapsed && 'justify-center',
          )}
        >
          {collapsed ? (
            <PanelLeftOpen className="h-4 w-4 shrink-0" aria-hidden />
          ) : (
            <PanelLeftClose className="h-4 w-4 shrink-0" aria-hidden />
          )}
          {!collapsed && <span>Collapse</span>}
        </button>
      </div>
    </aside>
  );
}

function NavSection({
  label,
  items,
  collapsed,
}: {
  label?: string;
  items: NavItem[];
  collapsed: boolean;
}): React.ReactElement {
  return (
    <div>
      {label && !collapsed ? (
        <p className="px-2.5 pb-2 text-[10px] font-semibold uppercase tracking-[0.1em] text-neutral-400 dark:text-neutral-500">
          {label}
        </p>
      ) : null}
      <ul className="space-y-0.5">
        {items.map((it) => (
          <li key={it.to}>
            <NavLink
              to={it.to}
              end={it.end}
              data-testid={`nav-${it.label.toLowerCase().replaceAll(' ', '-')}`}
              title={collapsed ? it.label : undefined}
              className={({ isActive }) =>
                cn(
                  'group relative flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-[13px] font-medium transition-colors duration-150',
                  collapsed && 'justify-center px-2',
                  isActive
                    ? 'bg-neutral-900 text-white dark:bg-neutral-100 dark:text-neutral-950'
                    : 'text-neutral-600 hover:bg-neutral-100 hover:text-neutral-900 dark:text-neutral-400 dark:hover:bg-neutral-900 dark:hover:text-neutral-100',
                )
              }
            >
              <it.icon className="h-[15px] w-[15px] shrink-0" aria-hidden />
              {!collapsed && <span>{it.label}</span>}
            </NavLink>
          </li>
        ))}
      </ul>
    </div>
  );
}

function BrandMark(): React.ReactElement {
  return (
    <div
      aria-hidden
      className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-neutral-900 text-white dark:bg-neutral-100 dark:text-neutral-950"
    >
      <Building2 className="h-3.5 w-3.5" />
    </div>
  );
}
