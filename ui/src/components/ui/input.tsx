import * as React from 'react';
import { cn } from '@/lib/cn';

export interface InputProps extends React.InputHTMLAttributes<HTMLInputElement> {
  invalid?: boolean;
  monospace?: boolean;
}

export const Input = React.forwardRef<HTMLInputElement, InputProps>(function Input(
  { className, type = 'text', invalid, monospace, ...rest },
  ref,
) {
  return (
    <input
      ref={ref}
      type={type}
      className={cn(
        'flex h-9 w-full rounded-md border bg-white px-3 text-sm text-neutral-900 placeholder:text-neutral-400 transition-colors duration-150',
        'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-neutral-900 focus-visible:ring-offset-1 focus-visible:ring-offset-white focus-visible:border-neutral-900',
        'disabled:cursor-not-allowed disabled:opacity-50',
        'dark:bg-neutral-950 dark:text-neutral-100 dark:placeholder:text-neutral-600',
        'dark:focus-visible:ring-neutral-100 dark:focus-visible:ring-offset-neutral-950 dark:focus-visible:border-neutral-100',
        invalid
          ? 'border-red-500 focus-visible:ring-red-500 focus-visible:border-red-500 dark:border-red-500 dark:focus-visible:ring-red-500 dark:focus-visible:border-red-500'
          : 'border-neutral-200 dark:border-neutral-800',
        monospace && 'font-mono tabular',
        className,
      )}
      {...rest}
    />
  );
});

export const Textarea = React.forwardRef<
  HTMLTextAreaElement,
  React.TextareaHTMLAttributes<HTMLTextAreaElement> & { invalid?: boolean; monospace?: boolean }
>(function Textarea({ className, invalid, monospace, ...rest }, ref) {
  return (
    <textarea
      ref={ref}
      className={cn(
        'flex w-full rounded-md border bg-white px-3 py-2 text-sm text-neutral-900 placeholder:text-neutral-400 transition-colors duration-150',
        'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-neutral-900 focus-visible:ring-offset-1 focus-visible:ring-offset-white focus-visible:border-neutral-900',
        'disabled:cursor-not-allowed disabled:opacity-50',
        'dark:bg-neutral-950 dark:text-neutral-100 dark:placeholder:text-neutral-600',
        'dark:focus-visible:ring-neutral-100 dark:focus-visible:ring-offset-neutral-950 dark:focus-visible:border-neutral-100',
        invalid
          ? 'border-red-500 focus-visible:ring-red-500 focus-visible:border-red-500'
          : 'border-neutral-200 dark:border-neutral-800',
        monospace && 'font-mono tabular',
        className,
      )}
      {...rest}
    />
  );
});
