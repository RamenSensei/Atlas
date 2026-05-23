import * as React from 'react';
import { Skeleton } from '@/components/ui/skeleton';

/** A neutral page-level loading skeleton used as Suspense fallback. */
export function PageSkeleton(): React.ReactElement {
  return (
    <div className="px-6 py-8 sm:px-8">
      <div className="mb-6 flex items-end justify-between">
        <div>
          <Skeleton className="h-7 w-48" />
          <Skeleton className="mt-3 h-3 w-72" />
        </div>
        <Skeleton className="h-8 w-24" />
      </div>
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {Array.from({ length: 4 }).map((_, i) => (
          <Skeleton key={i} className="h-32" />
        ))}
      </div>
      <div className="mt-6 grid grid-cols-1 gap-4 lg:grid-cols-3">
        <Skeleton className="h-80 lg:col-span-2" />
        <Skeleton className="h-80" />
      </div>
    </div>
  );
}
