import * as React from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { FileBox, Play, Rewind } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { useToast } from '@/components/ui/toast';
import { PageHeader } from '@/components/domain/PageHeader';
import { api, ApiError } from '@/lib/api';
import {
  formatBytes,
  formatCompact,
  formatMillis,
  formatRelativeTime,
} from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { cn } from '@/lib/cn';
import type { ReplayLog, ReplayRunResponse } from '@/lib/types';

export function ReplayPage(): React.ReactElement {
  useDocumentTitle('Replay');
  const { publish } = useToast();
  const [selected, setSelected] = React.useState<string | null>(null);
  const [result, setResult] = React.useState<ReplayRunResponse | null>(null);

  const logs = useQuery({
    queryKey: ['replay-logs'],
    queryFn: ({ signal }) => api.replayLogs({ signal }),
  });

  const run = useMutation({
    mutationFn: (log_name: string) => api.replayRun({ log_name }),
    onSuccess: (data) => {
      setResult(data);
      publish({
        variant: 'success',
        title: 'Replay complete',
        description: `${data.events_replayed.toLocaleString()} events in ${formatMillis(
          data.duration_ms,
        )}`,
      });
    },
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Replay failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const selectedLog = React.useMemo(
    () => logs.data?.logs.find((l) => l.name === selected) ?? null,
    [logs.data, selected],
  );

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Replay"
        subtitle="Deterministically replay an event log to verify reproducibility."
      />

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[320px_1fr]">
        <Card>
          <CardHeader>
            <CardTitle>Replay logs</CardTitle>
          </CardHeader>
          <CardContent className="p-0">
            <LogList
              isLoading={logs.isLoading}
              logs={logs.data?.logs ?? []}
              selected={selected}
              onSelect={(name) => {
                setSelected(name);
                setResult(null);
              }}
            />
          </CardContent>
        </Card>

        <div className="space-y-4">
          <Card>
            <CardHeader className="flex-row items-center justify-between gap-2">
              <CardTitle>
                {selectedLog ? selectedLog.name : 'Select a log to begin'}
              </CardTitle>
              <Button
                size="sm"
                data-testid="replay-run"
                disabled={!selected || run.isPending}
                onClick={() => selected && run.mutate(selected)}
              >
                <Play className="h-3.5 w-3.5" />
                {run.isPending ? 'Replaying…' : 'Run backtest'}
              </Button>
            </CardHeader>
            <CardContent>
              {!selectedLog ? (
                <Empty
                  icon={<FileBox className="h-4 w-4" />}
                  title="Pick a replay log"
                  description="Select an event log from the left to inspect its contents."
                />
              ) : (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                  <KV label="Size" value={formatBytes(selectedLog.size_bytes)} />
                  <KV
                    label="Events"
                    value={
                      selectedLog.events != null ? formatCompact(selectedLog.events) : '—'
                    }
                  />
                  <KV label="Modified" value={formatRelativeTime(selectedLog.modified)} />
                </div>
              )}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Result</CardTitle>
            </CardHeader>
            <CardContent>
              {run.isPending ? (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                  {Array.from({ length: 3 }).map((_, i) => (
                    <Skeleton key={i} className="h-12" />
                  ))}
                </div>
              ) : result ? (
                <div className="space-y-4">
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                    <KV
                      label="Events replayed"
                      value={result.events_replayed.toLocaleString()}
                    />
                    <KV label="Duration" value={formatMillis(result.duration_ms)} />
                    <KV
                      label="Checksum"
                      mono
                      value={result.checksum}
                      title={result.checksum}
                    />
                  </div>
                  {result.final_state && Object.keys(result.final_state).length > 0 ? (
                    <pre className="max-h-[280px] overflow-auto rounded-md border border-neutral-200 bg-neutral-50 p-3 font-mono text-[11px] leading-relaxed text-neutral-700 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-300">
                      {JSON.stringify(result.final_state, null, 2)}
                    </pre>
                  ) : null}
                </div>
              ) : (
                <Empty
                  icon={<Rewind className="h-4 w-4" />}
                  title="No replay yet"
                  description="Click ‘Run backtest’ to deterministically replay the selected log."
                  size="sm"
                />
              )}
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}

function LogList({
  logs,
  isLoading,
  selected,
  onSelect,
}: {
  logs: ReplayLog[];
  isLoading: boolean;
  selected: string | null;
  onSelect: (name: string) => void;
}): React.ReactElement {
  if (isLoading) {
    return (
      <ul className="space-y-1 p-3">
        {Array.from({ length: 4 }).map((_, i) => (
          <Skeleton key={i} className="h-10" />
        ))}
      </ul>
    );
  }

  if (logs.length === 0) {
    return (
      <Empty
        icon={<FileBox className="h-4 w-4" />}
        title="No replay logs found"
        description={
          <>
            Drop <code className="font-mono">.bin</code> files into{' '}
            <code className="font-mono">data/replay/</code> or generate one via the matching engine.
          </>
        }
      />
    );
  }

  return (
    <ul className="divide-y divide-neutral-100 dark:divide-neutral-900">
      {logs.map((l) => {
        const isActive = l.name === selected;
        return (
          <li key={l.name}>
            <button
              type="button"
              data-testid="replay-log-row"
              data-log-name={l.name}
              onClick={() => onSelect(l.name)}
              className={cn(
                'flex w-full items-center justify-between gap-3 px-4 py-2.5 text-left transition-colors duration-150',
                'hover:bg-neutral-50 dark:hover:bg-neutral-900',
                isActive && 'bg-neutral-100 dark:bg-neutral-900',
              )}
            >
              <span className="min-w-0 flex-1 truncate font-mono text-[12px] text-neutral-900 dark:text-neutral-100">
                {l.name}
              </span>
              <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
                {formatBytes(l.size_bytes)}
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function KV({
  label,
  value,
  mono,
  title,
}: {
  label: string;
  value: React.ReactNode;
  mono?: boolean;
  title?: string;
}): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-2 dark:border-neutral-800">
      <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </p>
      <p
        title={title}
        className={cn(
          'mt-1 truncate text-[14px]',
          mono ? 'font-mono text-[12px]' : 'tabular',
        )}
      >
        {value}
      </p>
    </div>
  );
}
