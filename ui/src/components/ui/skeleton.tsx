import * as React from 'react';
import { cn } from '@/lib/cn';

export function Skeleton({
  className,
  ...rest
}: React.HTMLAttributes<HTMLDivElement>): React.ReactElement {
  return (
    <div
      className={cn(
        'animate-pulse rounded bg-neutral-200/70 dark:bg-neutral-800/70',
        className,
      )}
      {...rest}
    />
  );
}
