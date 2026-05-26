import * as React from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Activity, Calculator } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { DataTable, type Column } from '@/components/domain/DataTable';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Slider } from '@/components/ui/slider';
import { api } from '@/lib/api';
import { formatBps, formatPrice, formatQty } from '@/lib/format';
import { cn } from '@/lib/cn';
import type {
  QuantExecutionPlanChild,
  QuantExecutionPlanResponse,
  QuantUrgency,
  Side,
} from '@/lib/types';

interface ExecutionPlannerProps {
  symbol: string;
}

export function ExecutionPlanner({ symbol }: ExecutionPlannerProps): React.ReactElement {
  const [side, setSide] = React.useState<Side>('buy');
  const [qty, setQty] = React.useState('0.1');
  const [horizon, setHorizon] = React.useState(15);
  const [slices, setSlices] = React.useState(10);
  const [participation, setParticipation] = React.useState(10);
  const [urgency, setUrgency] = React.useState<QuantUrgency>('balanced');

  const qtyNum = Number(qty);
  const disabled = !Number.isFinite(qtyNum) || qtyNum <= 0;

  const micro = useQuery({
    queryKey: ['quant-microstructure', symbol, qtyNum],
    queryFn: ({ signal }) => api.quantMicrostructure(symbol, 50, Math.max(qtyNum || 0, 0.0001), { signal }),
    refetchInterval: 2500,
    enabled: !disabled,
  });

  const plan = useMutation({
    mutationFn: () =>
      api.quantExecutionPlan({
        symbol,
        side,
        qty: qtyNum,
        horizon_minutes: horizon,
        slices,
        max_participation_pct: participation,
        urgency,
      }),
  });

  const result = plan.data;

  return (
    <Card data-testid="execution-planner-card">
      <CardHeader className="flex-row items-center justify-between gap-3">
        <CardTitle>Execution planner</CardTitle>
        <Badge variant={micro.data ? 'success' : 'outline'}>
          <Activity className="h-3 w-3" />
          {micro.data ? formatBps(micro.data.spread_bps, 2) : '—'}
        </Badge>
      </CardHeader>
      <CardContent>
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-[320px_1fr]">
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-2">
              <SideButton active={side === 'buy'} side="buy" onClick={() => setSide('buy')} />
              <SideButton active={side === 'sell'} side="sell" onClick={() => setSide('sell')} />
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1">
                <Label htmlFor="planner-qty">Quantity</Label>
                <Input
                  id="planner-qty"
                  data-testid="planner-qty"
                  type="number"
                  step="0.0001"
                  min="0"
                  monospace
                  value={qty}
                  onChange={(event) => setQty(event.target.value)}
                  invalid={qty.length > 0 && disabled}
                />
              </div>
              <div className="space-y-1">
                <Label htmlFor="planner-urgency">Urgency</Label>
                <Select value={urgency} onValueChange={(value) => setUrgency(value as QuantUrgency)}>
                  <SelectTrigger id="planner-urgency" data-testid="planner-urgency">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {(['passive', 'balanced', 'urgent'] as const).map((value) => (
                      <SelectItem key={value} value={value} data-testid={`planner-urgency-${value}`}>
                        {value.toUpperCase()}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            </div>

            <PlannerSlider
              label="Horizon"
              value={horizon}
              suffix="min"
              min={1}
              max={120}
              step={1}
              testId="planner-horizon"
              onChange={setHorizon}
            />
            <PlannerSlider
              label="Slices"
              value={slices}
              min={1}
              max={40}
              step={1}
              testId="planner-slices"
              onChange={setSlices}
            />
            <PlannerSlider
              label="Max participation"
              value={participation}
              suffix="%"
              min={1}
              max={50}
              step={1}
              testId="planner-participation"
              onChange={setParticipation}
            />

            <Button
              type="button"
              data-testid="planner-run"
              disabled={disabled || plan.isPending}
              onClick={() => plan.mutate()}
              className="w-full"
            >
              <Calculator className="h-4 w-4" />
              {plan.isPending ? 'Planning…' : 'Plan execution'}
            </Button>
          </div>

          <div className="min-w-0">
            <PlannerResult result={result} symbol={symbol} />
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

function SideButton({
  side,
  active,
  onClick,
}: {
  side: Side;
  active: boolean;
  onClick: () => void;
}): React.ReactElement {
  return (
    <button
      type="button"
      data-testid={`planner-side-${side}`}
      aria-pressed={active}
      onClick={onClick}
      className={cn(
        'h-9 rounded-md border text-[12px] font-semibold uppercase tracking-[0.08em] transition-colors',
        side === 'buy'
          ? active
            ? 'border-green-600 bg-green-600 text-white'
            : 'border-green-200 text-green-700 hover:bg-green-50 dark:border-green-900 dark:text-green-400 dark:hover:bg-green-950/30'
          : active
            ? 'border-red-600 bg-red-600 text-white'
            : 'border-red-200 text-red-700 hover:bg-red-50 dark:border-red-900 dark:text-red-400 dark:hover:bg-red-950/30',
      )}
    >
      {side}
    </button>
  );
}

function PlannerSlider({
  label,
  value,
  suffix,
  min,
  max,
  step,
  testId,
  onChange,
}: {
  label: string;
  value: number;
  suffix?: string;
  min: number;
  max: number;
  step: number;
  testId: string;
  onChange: (value: number) => void;
}): React.ReactElement {
  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-3">
        <Label>{label}</Label>
        <span className="font-mono text-[12px] text-neutral-600 dark:text-neutral-300">
          {value}{suffix ?? ''}
        </span>
      </div>
      <Slider
        data-testid={testId}
        min={min}
        max={max}
        step={step}
        value={[value]}
        onValueChange={(next) => onChange(next[0] ?? value)}
      />
    </div>
  );
}

function PlannerResult({
  result,
  symbol,
}: {
  result?: QuantExecutionPlanResponse;
  symbol: string;
}): React.ReactElement {
  if (!result) {
    return (
      <div className="flex min-h-[260px] items-center justify-center rounded-md border border-dashed border-neutral-200 text-[12px] text-neutral-500 dark:border-neutral-800 dark:text-neutral-400">
        <span className="font-mono">VWAP / slippage / child schedule</span>
      </div>
    );
  }

  const columns: Column<QuantExecutionPlanChild>[] = [
    {
      key: 'seq',
      header: '#',
      cell: (row) => <span className="font-mono">{row.seq}</span>,
    },
    {
      key: 'time',
      header: 'T+',
      align: 'right',
      cell: (row) => <span className="font-mono">{row.after_seconds}s</span>,
    },
    {
      key: 'qty',
      header: 'Qty',
      align: 'right',
      cell: (row) => <span className="font-mono">{formatQty(row.qty)}</span>,
    },
    {
      key: 'limit',
      header: 'Limit',
      align: 'right',
      cell: (row) => <span className="font-mono">{formatPrice(row.limit_price, { symbol })}</span>,
    },
    {
      key: 'style',
      header: 'Style',
      align: 'right',
      cell: (row) => <Badge>{row.style}</Badge>,
    },
  ];

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <ResultCell label="Expected VWAP" value={formatPrice(result.expected_vwap, { symbol })} />
        <ResultCell label="Slippage" value={formatBps(result.expected_slippage_bps, 2)} />
        <ResultCell label="Participation" value={`${result.participation_pct.toFixed(1)}%`} />
        <ResultCell label="Benchmark" value={formatPrice(result.benchmark_mid, { symbol })} />
      </div>
      <div className="flex flex-wrap gap-2">
        {result.risk_flags.length > 0 ? (
          result.risk_flags.map((flag) => (
            <Badge key={flag} variant="danger">
              {flag}
            </Badge>
          ))
        ) : (
          <Badge variant="success">within limits</Badge>
        )}
      </div>
      <DataTable
        rows={result.schedule.slice(0, 8)}
        columns={columns}
        rowKey={(row) => String(row.seq)}
        bordered
        emptyTitle="No child orders"
      />
    </div>
  );
}

function ResultCell({ label, value }: { label: string; value: React.ReactNode }): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-2 dark:border-neutral-800">
      <div className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </div>
      <div className="mt-1 truncate font-mono text-[13px] text-neutral-900 dark:text-neutral-100">
        {value}
      </div>
    </div>
  );
}
