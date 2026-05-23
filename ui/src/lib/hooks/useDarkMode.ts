import { useCallback, useEffect, useState } from 'react';

const STORAGE_KEY = 'atlas:theme';
type Theme = 'light' | 'dark';

function readInitialTheme(): Theme {
  if (typeof document === 'undefined') return 'light';
  // Index.html already applied the class before paint to avoid FOUC.
  return document.documentElement.classList.contains('dark') ? 'dark' : 'light';
}

function persist(theme: Theme): void {
  try {
    localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    /* no-op (e.g. private mode) */
  }
}

function applyTheme(theme: Theme): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  if (theme === 'dark') root.classList.add('dark');
  else root.classList.remove('dark');
  // Update <meta name=theme-color> with the new surface color.
  const meta = document.querySelector('meta[name="theme-color"]:not([media])');
  if (meta instanceof HTMLMetaElement) {
    meta.content = theme === 'dark' ? '#0a0a0a' : '#ffffff';
  }
}

export interface UseDarkModeResult {
  theme: Theme;
  isDark: boolean;
  toggle: () => void;
  set: (theme: Theme) => void;
}

/**
 * Theme controller backed by `localStorage`. Initial paint is handled by the
 * inline script in `index.html` to prevent FOUC.
 */
export function useDarkMode(): UseDarkModeResult {
  const [theme, setTheme] = useState<Theme>(readInitialTheme);

  // Sync system changes only when no explicit preference.
  useEffect(() => {
    const mql = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = (e: MediaQueryListEvent): void => {
      const stored = localStorage.getItem(STORAGE_KEY);
      if (!stored) {
        const next: Theme = e.matches ? 'dark' : 'light';
        applyTheme(next);
        setTheme(next);
      }
    };
    mql.addEventListener('change', onChange);
    return () => mql.removeEventListener('change', onChange);
  }, []);

  const set = useCallback((next: Theme) => {
    applyTheme(next);
    persist(next);
    setTheme(next);
  }, []);

  const toggle = useCallback(() => {
    const next: Theme = theme === 'dark' ? 'light' : 'dark';
    applyTheme(next);
    persist(next);
    setTheme(next);
  }, [theme]);

  return { theme, isDark: theme === 'dark', toggle, set };
}
