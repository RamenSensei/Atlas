import * as React from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Bot, ChevronDown, ChevronRight, Sparkles, Triangle } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { useToast } from '@/components/ui/toast';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { AgentTranscriptCard } from '@/components/domain/AgentTranscriptCard';
import { ApprovalRow } from '@/components/domain/ApprovalRow';
import { PageHeader } from '@/components/domain/PageHeader';
import { api, ApiError } from '@/lib/api';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import type { InvestigateResponse } from '@/lib/types';
import { cn } from '@/lib/cn';

export function CopilotPage(): React.ReactElement {
  useDocumentTitle('Copilot');
  const { publish } = useToast();
  const qc = useQueryClient();

  const [query, setQuery] = React.useState('');
  const [response, setResponse] = React.useState<InvestigateResponse | null>(null);

  const investigate = useMutation({
    mutationFn: () => api.investigate({ query }),
    onSuccess: (data) => {
      setResponse(data);
      qc.invalidateQueries({ queryKey: ['approvals'] });
      if (data.demo_mode) {
        publish({
          title: 'Demo mode',
          description: 'ANTHROPIC_API_KEY is not set on the ai-gateway — showing canned transcript.',
        });
      }
    },
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Investigation failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const approvals = useQuery({
    queryKey: ['approvals'],
    queryFn: ({ signal }) => api.approvals(20, { signal }),
    refetchInterval: 30_000,
  });

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Copilot"
        subtitle="A four-agent committee: microstructure analyst, risk officer, skeptic, and experiment manager."
      />

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1fr_320px]">
        {/* Main: query + transcript */}
        <div className="space-y-4">
          <Card>
            <CardHeader>
              <CardTitle>Investigation prompt</CardTitle>
            </CardHeader>
            <CardContent>
              <Textarea
                data-testid="copilot-query"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="e.g. The BTC-USD inside spread widened to 8 bps for 30 minutes around 14:00 UTC. What might explain it?"
                rows={4}
              />
              <div className="mt-3 flex items-center justify-between gap-3">
                <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
                  Plain text. The committee returns a structured transcript with optional experiment
                  config.
                </p>
                <Button
                  data-testid="copilot-investigate"
                  onClick={() => investigate.mutate()}
                  disabled={!query.trim() || investigate.isPending}
                  size="md"
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  {investigate.isPending ? 'Investigating…' : 'Investigate'}
                </Button>
              </div>
            </CardContent>
          </Card>

          {investigate.isPending ? (
            <Card>
              <CardContent>
                <div className="space-y-3">
                  {Array.from({ length: 3 }).map((_, i) => (
                    <Skeleton key={i} className="h-24" />
                  ))}
                </div>
              </CardContent>
            </Card>
          ) : response ? (
            <>
              {response.demo_mode ? (
                <div className="flex items-start gap-3 rounded-md border-l-2 border-l-neutral-900 bg-neutral-50 px-4 py-3 text-[12px] text-neutral-700 dark:border-l-neutral-100 dark:bg-neutral-900 dark:text-neutral-300">
                  <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.1em] text-neutral-500 dark:text-neutral-400">
                    Demo mode
                  </span>
                  <span>
                    The ai-gateway is returning a canned transcript because{' '}
                    <code className="font-mono">ANTHROPIC_API_KEY</code> is not set.
                  </span>
                </div>
              ) : null}

              <Card>
                <CardHeader className="flex-row items-center justify-between gap-2">
                  <CardTitle>Committee transcript</CardTitle>
                  <ConfidenceBig value={response.overall_confidence} />
                </CardHeader>
                <CardContent>
                  <ul className="space-y-3">
                    {response.transcript.map((msg, i) => (
                      <li key={i}>
                        <AgentTranscriptCard message={msg} />
                      </li>
                    ))}
                  </ul>
                </CardContent>
              </Card>

              {response.experiment_config &&
              Object.keys(response.experiment_config).length > 0 ? (
                <ExperimentConfigBlock config={response.experiment_config} />
              ) : null}
            </>
          ) : (
            <Card>
              <CardContent>
                <Empty
                  icon={<Bot className="h-4 w-4" />}
                  title="No investigation yet"
                  description="Ask a question above to receive a structured response from the committee."
                />
              </CardContent>
            </Card>
          )}
        </div>

        {/* Side: approvals */}
        <Card className="h-fit">
          <CardHeader>
            <CardTitle>Pending approvals</CardTitle>
          </CardHeader>
          <CardContent>
            {approvals.isLoading ? (
              <div className="space-y-2">
                {Array.from({ length: 3 }).map((_, i) => (
                  <Skeleton key={i} className="h-24" />
                ))}
              </div>
            ) : approvals.data && approvals.data.pending.length > 0 ? (
              <ul className="space-y-2">
                {approvals.data.pending.map((p) => (
                  <ApprovalRow
                    key={p.id}
                    item={p}
                    actor="operator@local"
                    onResolved={() => qc.invalidateQueries({ queryKey: ['approvals'] })}
                  />
                ))}
              </ul>
            ) : (
              <Empty
                size="sm"
                icon={<Triangle className="h-4 w-4" />}
                title="Queue empty"
                description="No high-risk actions awaiting review."
              />
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  );
}

function ConfidenceBig({ value }: { value: number }): React.ReactElement {
  const pct = Math.round(Math.max(0, Math.min(1, value)) * 100);
  return (
    <div className="flex items-baseline gap-2">
      <span className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        Overall confidence
      </span>
      <span
        className={cn(
          'display font-mono text-[18px] font-semibold tabular tracking-tight',
          pct >= 80
            ? 'text-green-600 dark:text-green-400'
            : pct >= 50
            ? 'text-neutral-900 dark:text-neutral-100'
            : 'text-red-600 dark:text-red-400',
        )}
      >
        {pct}%
      </span>
    </div>
  );
}

function ExperimentConfigBlock({
  config,
}: {
  config: Record<string, unknown>;
}): React.ReactElement {
  const [open, setOpen] = React.useState(false);
  return (
    <Card>
      <CardHeader className="pb-2">
        <button
          type="button"
          data-testid="copilot-experiment-toggle"
          onClick={() => setOpen((o) => !o)}
          className="-mx-1 flex w-full items-center justify-between rounded px-1 py-1 text-left"
          aria-expanded={open}
        >
          <CardTitle>Experiment config</CardTitle>
          {open ? (
            <ChevronDown className="h-4 w-4 text-neutral-500" />
          ) : (
            <ChevronRight className="h-4 w-4 text-neutral-500" />
          )}
        </button>
      </CardHeader>
      {open ? (
        <CardContent className="pt-0">
          <pre className="max-h-[320px] overflow-auto rounded-md border border-neutral-200 bg-neutral-50 p-3 font-mono text-[11px] leading-relaxed text-neutral-700 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-300">
            {JSON.stringify(config, null, 2)}
          </pre>
          <div className="mt-2 flex items-center gap-2">
            <Badge variant="outline">read-only</Badge>
            <span className="text-[11px] text-neutral-500 dark:text-neutral-400">
              Submit through the approval queue to execute.
            </span>
          </div>
        </CardContent>
      ) : null}
    </Card>
  );
}
