import * as React from 'react';
import { cn } from '@/lib/cn';
import { formatRelativeTime } from '@/lib/format';
import type { TranscriptMessage } from '@/lib/types';

interface AgentTranscriptCardProps {
  message: TranscriptMessage;
  className?: string;
}

const ROLE_LABELS: Record<string, string> = {
  microstructure_analyst: 'Microstructure analyst',
  risk_officer: 'Risk officer',
  skeptic: 'Skeptic',
  experiment_manager: 'Experiment manager',
};

function pickIntent(agent: string): 'a' | 'b' | 'c' | 'd' {
  const map: Record<string, 'a' | 'b' | 'c' | 'd'> = {
    microstructure_analyst: 'a',
    risk_officer: 'b',
    skeptic: 'c',
    experiment_manager: 'd',
  };
  return map[agent] ?? 'a';
}

const SWATCHES: Record<'a' | 'b' | 'c' | 'd', string> = {
  a: 'border-neutral-300 dark:border-neutral-600',
  b: 'border-red-500/40',
  c: 'border-neutral-400 dark:border-neutral-500',
  d: 'border-green-500/40',
};

export function AgentTranscriptCard({
  message,
  className,
}: AgentTranscriptCardProps): React.ReactElement {
  const intent = pickIntent(message.agent);
  const label = ROLE_LABELS[message.agent] ?? message.role ?? message.agent;
  const lines = message.content.split(/\n\n+/).map((p) => p.trim()).filter(Boolean);

  return (
    <article
      className={cn(
        'rounded-lg border bg-white p-5 transition-colors duration-150 hover:border-neutral-300 dark:bg-neutral-950 dark:hover:border-neutral-700',
        'border-l-2',
        SWATCHES[intent],
        'border-neutral-200 dark:border-neutral-800',
        className,
      )}
    >
      <header className="flex items-baseline justify-between gap-2">
        <div className="flex items-baseline gap-2">
          <span className="font-mono text-[12px] text-neutral-900 dark:text-neutral-100">
            {message.agent}
          </span>
          <span className="text-[11px] uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
            · {label}
          </span>
        </div>
        <span className="font-mono text-[11px] text-neutral-400 dark:text-neutral-500">
          {formatRelativeTime(message.ts)}
        </span>
      </header>

      <div className="mt-3 space-y-3 text-[13.5px] leading-[1.65] text-neutral-700 dark:text-neutral-300">
        {lines.length > 0 ? (
          lines.map((p, i) => <p key={i}>{p}</p>)
        ) : (
          <p className="text-neutral-400 dark:text-neutral-600">No content.</p>
        )}
      </div>

      {message.confidence != null ? (
        <footer className="mt-4 flex items-center gap-2">
          <span className="text-[10px] font-medium uppercase tracking-[0.1em] text-neutral-500 dark:text-neutral-400">
            Confidence
          </span>
          <ConfidenceBar value={message.confidence} />
          <span className="font-mono text-[11px] text-neutral-600 dark:text-neutral-400">
            {(message.confidence * 100).toFixed(0)}%
          </span>
        </footer>
      ) : null}
    </article>
  );
}

function ConfidenceBar({ value }: { value: number }): React.ReactElement {
  const pct = Math.max(0, Math.min(1, value)) * 100;
  return (
    <span
      aria-hidden
      className="relative inline-block h-1 w-24 overflow-hidden rounded-full bg-neutral-200 dark:bg-neutral-800"
    >
      <span
        className="absolute inset-y-0 left-0 bg-neutral-900 dark:bg-neutral-100"
        style={{ width: `${pct}%` }}
      />
    </span>
  );
}
