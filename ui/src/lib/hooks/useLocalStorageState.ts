import * as React from 'react';

interface Options<T> {
  revive?: (value: unknown) => T;
}

export function useLocalStorageState<T>(
  key: string,
  fallback: T,
  options: Options<T> = {},
): [T, React.Dispatch<React.SetStateAction<T>>] {
  const [value, setValue] = React.useState<T>(() => {
    if (typeof localStorage === 'undefined') return fallback;
    try {
      const raw = localStorage.getItem(key);
      if (raw == null) return fallback;
      const parsed = JSON.parse(raw) as unknown;
      return options.revive ? options.revive(parsed) : (parsed as T);
    } catch {
      return fallback;
    }
  });

  React.useEffect(() => {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      /* localStorage may be unavailable in private or constrained contexts. */
    }
  }, [key, value]);

  return [value, setValue];
}
