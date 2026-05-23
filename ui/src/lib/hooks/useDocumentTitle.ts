import { useEffect } from 'react';

const BASE = 'Atlas-MARS';

/** Set the document title; restores nothing on unmount (intentional). */
export function useDocumentTitle(title: string | undefined): void {
  useEffect(() => {
    document.title = title ? `${title} · ${BASE}` : BASE;
  }, [title]);
}
