import * as React from 'react';
import { Link } from 'react-router-dom';
import { ArrowLeft } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';

export function NotFoundPage(): React.ReactElement {
  useDocumentTitle('404');
  return (
    <div className="flex h-[calc(100vh-3.5rem)] items-center justify-center px-6">
      <div className="max-w-md text-center">
        <p className="font-mono text-[12px] uppercase tracking-[0.16em] text-neutral-500 dark:text-neutral-400">
          404
        </p>
        <h2 className="display mt-3 text-3xl font-semibold tracking-tight">
          That page does not exist.
        </h2>
        <p className="mt-3 text-[13.5px] leading-relaxed text-neutral-500 dark:text-neutral-400">
          The path you requested is not part of the dashboard. The most-used pages are linked from
          the sidebar.
        </p>
        <Button asChild className="mt-6">
          <Link to="/">
            <ArrowLeft className="h-3.5 w-3.5" /> Back to dashboard
          </Link>
        </Button>
      </div>
    </div>
  );
}
