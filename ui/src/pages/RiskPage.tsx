import * as React from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ShieldCheck, ShieldOff, AlertTriangle } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { Input, Textarea } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { useToast } from '@/components/ui/toast';
import { DataTable, type Column } from '@/components/domain/DataTable';
import { PageHeader } from '@/components/domain/PageHeader';
import { api, ApiError } from '@/lib/api';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { formatClock, truncateId } from '@/lib/format';
import { cn } from '@/lib/cn';
import type { MetricsSummary, RiskRejection, RiskRule } from '@/lib/types';

export function RiskPage(): React.ReactElement {
  useDocumentTitle('Risk');
  const { publish } = useToast();
  const qc = useQueryClient();

  const metrics = useQuery({
    queryKey: ['metrics-summary'],
    queryFn: ({ signal }) => api.metricsSummary({ signal }),
    refetchInterval: 5000,
  });

  const rules = useQuery({
    queryKey: ['risk-rules'],
    queryFn: ({ signal }) => api.riskRules({ signal }),
  });

  const rejections = useQuery({
    queryKey: ['recent-rejections', 20],
    queryFn: ({ signal }) => api.recentRejections(20, { signal }),
    refetchInterval: 10_000,
  });

  const remoteHalted = metrics.data?.kill_switch_on === true;
  const [pending, setPending] = React.useState<boolean>(remoteHalted);
  const [reason, setReason] = React.useState<string>('');
  const [actor, setActor] = React.useState<string>('operator@local');
  const [knownHalted, setKnownHalted] = React.useState<boolean | null>(null);

  const halted = knownHalted ?? remoteHalted;

  // Sync local toggle when remote state updates.
  React.useEffect(() => {
    if (metrics.data?.source === 'live') {
      setKnownHalted(remoteHalted);
      setPending(remoteHalted);
      return;
    }
    if (knownHalted === null) setPending(remoteHalted);
  }, [knownHalted, metrics.data?.source, remoteHalted]);

  const apply = useMutation({
    mutationFn: () =>
      api.killSwitch({
        on: pending,
        reason: reason.trim() || undefined,
        actor: actor.trim() || undefined,
      }),
    onSuccess: (data) => {
      setKnownHalted(data.kill_switch.on);
      setPending(data.kill_switch.on);
      const patchMetrics = (old: MetricsSummary | undefined): MetricsSummary | undefined =>
        old ? { ...old, kill_switch_on: data.kill_switch.on } : old;
      qc.setQueryData<MetricsSummary>(['metrics-summary'], patchMetrics);
      qc.setQueryData<MetricsSummary>(['metrics-summary-killswitch'], patchMetrics);
      publish({
        variant: data.kill_switch.on ? 'danger' : 'success',
        title: data.kill_switch.on ? 'Kill switch engaged' : 'Trading resumed',
        description: actor ? `actor ${actor}` : undefined,
      });
      qc.invalidateQueries({ queryKey: ['metrics-summary'] });
      qc.invalidateQueries({ queryKey: ['metrics-summary-killswitch'] });
    },
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Kill switch update failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const dirty = pending !== halted || reason.length > 0;

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Risk"
        subtitle="Pre-trade guards and the global kill switch. Changes here are audited."
      />

      {/* Kill switch */}
      <Card className="overflow-hidden">
        <CardContent className="p-0">
          <div className="grid grid-cols-1 gap-6 p-6 md:grid-cols-[1fr_auto]">
            <div className="flex flex-col gap-3">
              <div className="flex items-center gap-3">
                {halted ? (
                  <ShieldOff className="h-5 w-5 text-red-500" aria-hidden />
                ) : (
                  <ShieldCheck className="h-5 w-5 text-green-500" aria-hidden />
                )}
                <h3 className="display text-[26px] font-semibold tracking-tight">
                  Kill switch is{' '}
                  <span
                    className={cn(
                      halted ? 'text-red-600 dark:text-red-400' : 'text-green-600 dark:text-green-400',
                    )}
                  >
                    {halted ? 'HALTED' : 'LIVE'}
                  </span>
                </h3>
              </div>
              <p className="max-w-xl text-sm text-neutral-500 dark:text-neutral-400">
                Engaging the kill switch immediately blocks new orders across all symbols. Already
                resting orders are unaffected. Disengage to resume.
              </p>
              <div className="grid max-w-2xl grid-cols-1 gap-4 sm:grid-cols-2">
                <div>
                  <Label htmlFor="ks-actor" className="mb-1">
                    Actor
                  </Label>
                  <Input
                    id="ks-actor"
                    data-testid="risk-actor"
                    monospace
                    value={actor}
                    onChange={(e) => setActor(e.target.value)}
                    placeholder="email or operator id"
                  />
                </div>
                <div className="flex items-end gap-3">
                  <div className="flex flex-col gap-1">
                    <Label htmlFor="ks-toggle" className="mb-1">
                      Desired state
                    </Label>
                    <div className="flex h-9 items-center gap-3 rounded-md border border-neutral-200 px-3 dark:border-neutral-800">
                      <Switch
                        id="ks-toggle"
                        data-testid="risk-kill-toggle"
                        checked={pending}
                        onCheckedChange={setPending}
                      />
                      <span className="text-sm">{pending ? 'Halt' : 'Run'}</span>
                    </div>
                  </div>
                </div>
              </div>
              <div>
                <Label htmlFor="ks-reason" className="mb-1">
                  Reason
                </Label>
                <Textarea
                  id="ks-reason"
                  data-testid="risk-reason"
                  value={reason}
                  onChange={(e) => setReason(e.target.value)}
                  placeholder="e.g. observing latency anomaly on BTC-USD"
                  rows={2}
                />
              </div>
            </div>

            <div className="flex flex-col gap-3 self-start md:items-end">
              <Button
                variant={pending ? 'destructive' : 'default'}
                data-testid="risk-apply"
                onClick={() => apply.mutate()}
                disabled={!dirty || apply.isPending}
                size="lg"
              >
                {apply.isPending ? 'Applying…' : 'Apply change'}
              </Button>
              <p className="text-[11px] text-neutral-400 dark:text-neutral-500">
                Audited as <span className="font-mono">{actor || 'operator@local'}</span>
              </p>
            </div>
          </div>
        </CardContent>
      </Card>

      {/* Rules */}
      <section className="mt-6 grid grid-cols-1 gap-4 lg:grid-cols-5">
        <Card className="lg:col-span-3">
          <CardHeader>
            <CardTitle>Pre-trade rules</CardTitle>
          </CardHeader>
          <CardContent className="p-0">
            <RulesTable rows={rules.data?.rules ?? []} isLoading={rules.isLoading} />
          </CardContent>
        </Card>

        <Card className="lg:col-span-2">
          <CardHeader>
            <CardTitle>Recent rejections</CardTitle>
          </CardHeader>
          <CardContent className="p-0">
            <RejectionsTable
              rows={rejections.data?.rejections ?? []}
              isLoading={rejections.isLoading}
            />
          </CardContent>
        </Card>
      </section>
    </div>
  );
}

// -----------------------------------------------------------------------------

function severityVariant(s: string): 'danger' | 'warning' | 'info' {
  if (s === 'block') return 'danger';
  if (s === 'warn') return 'warning';
  return 'info';
}

function RulesTable({
  rows,
  isLoading,
}: {
  rows: RiskRule[];
  isLoading: boolean;
}): React.ReactElement {
  const columns: Column<RiskRule>[] = [
    {
      key: 'id',
      header: 'ID',
      cell: (r) => <span className="font-mono text-[12px]">{r.id}</span>,
      width: 'w-[120px]',
    },
    { key: 'name', header: 'Name', cell: (r) => r.name },
    {
      key: 'severity',
      header: 'Severity',
      cell: (r) => <Badge variant={severityVariant(r.severity)}>{r.severity}</Badge>,
      width: 'w-[110px]',
    },
    {
      key: 'enabled',
      header: 'State',
      cell: (r) =>
        r.enabled ? <Badge variant="success">Enabled</Badge> : <Badge variant="outline">Off</Badge>,
      width: 'w-[100px]',
    },
    {
      key: 'config',
      header: 'Config',
      cell: (r) => (
        <code className="block max-w-[260px] truncate font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
          {Object.keys(r.config).length === 0 ? '—' : JSON.stringify(r.config)}
        </code>
      ),
    },
  ];

  return (
    <DataTable
      rows={rows}
      columns={columns}
      isLoading={isLoading}
      rowKey={(r) => r.id}
      bordered={false}
      emptyTitle="No rules configured"
      emptyDescription="The risk engine has not registered any rules yet."
    />
  );
}

function RejectionsTable({
  rows,
  isLoading,
}: {
  rows: RiskRejection[];
  isLoading: boolean;
}): React.ReactElement {
  const columns: Column<RiskRejection>[] = [
    {
      key: 'ts',
      header: 'Time',
      cell: (r) => (
        <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
          {formatClock(r.ts)}
        </span>
      ),
      width: 'w-[88px]',
    },
    {
      key: 'order',
      header: 'Order',
      cell: (r) => <span className="font-mono text-[11px]">{truncateId(r.order_id)}</span>,
    },
    {
      key: 'rule',
      header: 'Rule',
      cell: (r) => <Badge variant="outline" monospace>{r.rule_id}</Badge>,
    },
    {
      key: 'reason',
      header: 'Reason',
      cell: (r) => <span className="text-[12px]">{r.reason}</span>,
    },
  ];

  return (
    <DataTable
      rows={rows}
      columns={columns}
      isLoading={isLoading}
      rowKey={(r, i) => `${r.order_id}-${i}`}
      bordered={false}
      emptyTitle="No recent rejections"
      emptyDescription={
        <>
          When orders fail pre-trade checks they will appear here.{' '}
          <span className="inline-flex items-center gap-1 text-neutral-400 dark:text-neutral-600">
            <AlertTriangle className="h-3 w-3" />
            Healthy if empty.
          </span>
        </>
      }
    />
  );
}
