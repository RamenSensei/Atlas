import * as React from 'react';
import * as ToastPrimitive from '@radix-ui/react-toast';
import { X } from 'lucide-react';
import { cn } from '@/lib/cn';

export const ToastProvider = ToastPrimitive.Provider;

export const ToastViewport = React.forwardRef<
  React.ElementRef<typeof ToastPrimitive.Viewport>,
  React.ComponentPropsWithoutRef<typeof ToastPrimitive.Viewport>
>(function ToastViewport({ className, ...rest }, ref) {
  return (
    <ToastPrimitive.Viewport
      ref={ref}
      className={cn(
        'fixed bottom-0 right-0 z-[100] flex max-h-screen w-full flex-col gap-2 p-4 sm:bottom-4 sm:right-4 sm:max-w-sm',
        className,
      )}
      {...rest}
    />
  );
});

type ToastVariant = 'default' | 'success' | 'danger';

const VARIANT_BORDER: Record<ToastVariant, string> = {
  default: 'border-neutral-200 dark:border-neutral-800',
  success: 'border-green-500/40',
  danger: 'border-red-500/40',
};
const VARIANT_DOT: Record<ToastVariant, string> = {
  default: 'bg-neutral-400 dark:bg-neutral-500',
  success: 'bg-green-500',
  danger: 'bg-red-500',
};

interface ToastRootProps extends React.ComponentPropsWithoutRef<typeof ToastPrimitive.Root> {
  variant?: ToastVariant;
}

export const Toast = React.forwardRef<React.ElementRef<typeof ToastPrimitive.Root>, ToastRootProps>(
  function Toast({ className, variant = 'default', children, ...rest }, ref) {
    return (
      <ToastPrimitive.Root
        ref={ref}
        className={cn(
          'group pointer-events-auto relative flex w-full items-start gap-3 overflow-hidden rounded-md border bg-white p-3 pr-9 shadow-md',
          'dark:bg-neutral-950',
          'data-[state=open]:animate-toast-in',
          'data-[swipe=move]:translate-x-[var(--radix-toast-swipe-move-x)] data-[swipe=cancel]:translate-x-0 data-[swipe=cancel]:transition-transform',
          VARIANT_BORDER[variant],
          className,
        )}
        {...rest}
      >
        <span className={cn('mt-1 inline-block h-1.5 w-1.5 shrink-0 rounded-full', VARIANT_DOT[variant])} />
        <div className="flex-1">{children}</div>
        <ToastPrimitive.Close
          className={cn(
            'absolute right-2 top-2 inline-flex h-6 w-6 items-center justify-center rounded text-neutral-500 transition-colors duration-150',
            'hover:text-neutral-900 dark:hover:text-neutral-100',
            'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-neutral-900 dark:focus-visible:ring-neutral-100',
          )}
        >
          <X className="h-3.5 w-3.5" />
        </ToastPrimitive.Close>
      </ToastPrimitive.Root>
    );
  },
);

export const ToastTitle = React.forwardRef<
  React.ElementRef<typeof ToastPrimitive.Title>,
  React.ComponentPropsWithoutRef<typeof ToastPrimitive.Title>
>(function ToastTitle({ className, ...rest }, ref) {
  return (
    <ToastPrimitive.Title
      ref={ref}
      className={cn('text-sm font-semibold text-neutral-900 dark:text-neutral-100', className)}
      {...rest}
    />
  );
});

export const ToastDescription = React.forwardRef<
  React.ElementRef<typeof ToastPrimitive.Description>,
  React.ComponentPropsWithoutRef<typeof ToastPrimitive.Description>
>(function ToastDescription({ className, ...rest }, ref) {
  return (
    <ToastPrimitive.Description
      ref={ref}
      className={cn('mt-0.5 text-[13px] text-neutral-600 dark:text-neutral-400', className)}
      {...rest}
    />
  );
});

// -----------------------------------------------------------------------------
// Imperative toast() helper backed by a small React context.
// -----------------------------------------------------------------------------

export interface ToastPayload {
  title?: string;
  description?: string;
  variant?: ToastVariant;
  durationMs?: number;
}

interface ToastEntry extends ToastPayload {
  id: number;
}

export interface ToastContextValue {
  publish: (payload: ToastPayload) => void;
}

const ToastContext = React.createContext<ToastContextValue | null>(null);

export function useToast(): ToastContextValue {
  const ctx = React.useContext(ToastContext);
  if (!ctx) throw new Error('useToast must be used within <Toaster>');
  return ctx;
}

export function Toaster({ children }: { children: React.ReactNode }): React.ReactElement {
  const [items, setItems] = React.useState<ToastEntry[]>([]);
  const idRef = React.useRef(0);

  const publish = React.useCallback((payload: ToastPayload) => {
    idRef.current += 1;
    const id = idRef.current;
    setItems((prev) => [...prev, { id, ...payload }]);
  }, []);

  const remove = React.useCallback((id: number) => {
    setItems((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const value = React.useMemo(() => ({ publish }), [publish]);

  return (
    <ToastContext.Provider value={value}>
      <ToastProvider swipeDirection="right">
        {children}
        {items.map((t) => (
          <Toast
            key={t.id}
            variant={t.variant ?? 'default'}
            duration={t.durationMs ?? 4500}
            onOpenChange={(open) => {
              if (!open) remove(t.id);
            }}
          >
            {t.title ? <ToastTitle>{t.title}</ToastTitle> : null}
            {t.description ? <ToastDescription>{t.description}</ToastDescription> : null}
          </Toast>
        ))}
        <ToastViewport />
      </ToastProvider>
    </ToastContext.Provider>
  );
}
