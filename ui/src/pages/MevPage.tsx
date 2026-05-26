import * as React from 'react';
import { useMutation } from '@tanstack/react-query';
import { Plus, Trash2 } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Badge } from '@/components/ui/badge';
import { useToast } from '@/components/ui/toast';
import { Empty } from '@/components/ui/empty';
import { PageHeader } from '@/components/domain/PageHeader';
import { DataTable, type Column } from '@/components/domain/DataTable';
import { api, ApiError } from '@/lib/api';
import {
  formatNumber,
  formatPct,
  formatPrice,
  formatQty,
} from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { cn } from '@/lib/cn';
import type {
  ArbitrageResponse,
  BatchAuctionResponse,
  BatchOrder,
  SandwichResponse,
} from '@/lib/types';

export function MevPage(): React.ReactElement {
  useDocumentTitle('MEV');

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="MEV"
        subtitle="Arbitrage, sandwich, and batch auctions — simulations against pool state."
      />
      <Tabs defaultValue="arb">
        <TabsList>
          <TabsTrigger value="arb" data-testid="mev-tab-arb">
            Arbitrage
          </TabsTrigger>
          <TabsTrigger value="sand" data-testid="mev-tab-sandwich">
            Sandwich
          </TabsTrigger>
          <TabsTrigger value="batch" data-testid="mev-tab-batch">
            Batch auction
          </TabsTrigger>
        </TabsList>
        <TabsContent value="arb">
          <ArbitrageTab />
        </TabsContent>
        <TabsContent value="sand">
          <SandwichTab />
        </TabsContent>
        <TabsContent value="batch">
          <BatchAuctionTab />
        </TabsContent>
      </Tabs>
    </div>
  );
}

// -----------------------------------------------------------------------------
// Arbitrage
// -----------------------------------------------------------------------------

function ArbitrageTab(): React.ReactElement {
  const { publish } = useToast();
  const [cexBid, setCexBid] = React.useState('1998');
  const [cexAsk, setCexAsk] = React.useState('2002');
  const [reserveX, setReserveX] = React.useState('1000');
  const [reserveY, setReserveY] = React.useState('2010000');
  const [feeBps, setFeeBps] = React.useState('30');
  const [result, setResult] = React.useState<ArbitrageResponse | null>(null);

  const scan = useMutation({
    mutationFn: () =>
      api.arbitrage({
        cex_bid: parseFloat(cexBid),
        cex_ask: parseFloat(cexAsk),
        pool: {
          reserve_x: parseFloat(reserveX),
          reserve_y: parseFloat(reserveY),
          fee_bps: parseInt(feeBps, 10),
        },
      }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Scan failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const dexMid = parseFloat(reserveY) / parseFloat(reserveX);

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Inputs</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <Field id="bid" label="CEX bid" value={cexBid} onChange={setCexBid} />
              <Field id="ask" label="CEX ask" value={cexAsk} onChange={setCexAsk} />
            </div>
            <div className="grid grid-cols-3 gap-3">
              <Field id="rx" label="Reserve X" value={reserveX} onChange={setReserveX} />
              <Field id="ry" label="Reserve Y" value={reserveY} onChange={setReserveY} />
              <Field id="fee" label="Fee (bps)" value={feeBps} onChange={setFeeBps} />
            </div>
            <Button
              size="lg"
              className="w-full"
              data-testid="mev-arb-scan"
              disabled={scan.isPending}
              onClick={() => scan.mutate()}
            >
              {scan.isPending ? 'Scanning…' : 'Scan for arbitrage'}
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Opportunity</CardTitle>
        </CardHeader>
        <CardContent>
          {result ? (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                {result.direction === 'none' ? (
                  <Badge variant="outline">No opportunity</Badge>
                ) : (
                  <Badge variant="success" monospace>
                    {result.direction.replace('_', ' → ')}
                  </Badge>
                )}
                <Badge variant={result.profitable ? 'success' : 'danger'}>
                  {result.profitable ? 'Profitable' : 'Unprofitable'}
                </Badge>
              </div>
              <div className="grid grid-cols-2 gap-3">
                <Big label="Profit" value={formatNumber(result.profit_quote)} intent={result.profitable ? 'success' : 'danger'} />
                <Big label="Optimal size" value={formatQty(result.optimal_size)} />
                <KV label="DEX marginal price" value={formatPrice(result.marginal_dex_price)} />
                <KV label="DEX mid" value={formatPrice(dexMid)} />
              </div>
            </div>
          ) : (
            <EmptyResult />
          )}
        </CardContent>
      </Card>

      <Card className="lg:col-span-2">
        <CardHeader>
          <CardTitle>Spread visualization</CardTitle>
        </CardHeader>
        <CardContent>
          <SpreadStrip
            cexBid={parseFloat(cexBid)}
            cexAsk={parseFloat(cexAsk)}
            dexMid={dexMid}
            profitable={result?.profitable}
            direction={result?.direction}
          />
        </CardContent>
      </Card>
    </div>
  );
}

function SpreadStrip({
  cexBid,
  cexAsk,
  dexMid,
  profitable,
  direction,
}: {
  cexBid: number;
  cexAsk: number;
  dexMid: number;
  profitable?: boolean;
  direction?: 'none' | 'cex_to_dex' | 'dex_to_cex';
}): React.ReactElement {
  if (!Number.isFinite(cexBid) || !Number.isFinite(cexAsk) || !Number.isFinite(dexMid)) {
    return (
      <div className="flex h-24 items-center justify-center text-[12px] text-neutral-400 dark:text-neutral-600">
        Enter valid inputs to visualize.
      </div>
    );
  }
  const min = Math.min(cexBid, cexAsk, dexMid);
  const max = Math.max(cexBid, cexAsk, dexMid);
  const pad = (max - min) * 0.15 || 1;
  const lo = min - pad;
  const hi = max + pad;
  const pos = (v: number): number => ((v - lo) / (hi - lo)) * 100;

  return (
    <div className="space-y-3">
      <div className="relative h-16 rounded-md border border-neutral-200 bg-neutral-50 dark:border-neutral-800 dark:bg-neutral-900">
        {/* CEX bid-ask range */}
        <div
          className="absolute inset-y-3 rounded bg-neutral-300/30 dark:bg-neutral-700/40"
          style={{ left: `${pos(Math.min(cexBid, cexAsk))}%`, width: `${pos(Math.max(cexBid, cexAsk)) - pos(Math.min(cexBid, cexAsk))}%` }}
          aria-label="CEX bid-ask range"
        />
        {/* CEX markers */}
        <Tick at={pos(cexBid)} label="CEX bid" color="bid" />
        <Tick at={pos(cexAsk)} label="CEX ask" color="ask" />
        {/* DEX mid */}
        <Tick at={pos(dexMid)} label="DEX mid" color={profitable ? 'profit' : 'neutral'} />
      </div>
      <div className="flex items-center justify-between font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
        <span>{formatPrice(lo)}</span>
        <span>{formatPrice(hi)}</span>
      </div>
      {direction && direction !== 'none' ? (
        <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
          Profitable direction: <span className="font-mono">{direction}</span>
        </p>
      ) : null}
    </div>
  );
}

function Tick({
  at,
  label,
  color,
}: {
  at: number;
  label: string;
  color: 'bid' | 'ask' | 'profit' | 'neutral';
}): React.ReactElement {
  const colorMap = {
    bid: 'bg-green-500',
    ask: 'bg-red-500',
    profit: 'bg-green-500',
    neutral: 'bg-neutral-700 dark:bg-neutral-300',
  } as const;
  return (
    <div
      className="absolute inset-y-0 flex flex-col items-center"
      style={{ left: `${at}%`, transform: 'translateX(-50%)' }}
    >
      <span className={cn('mt-1 h-3 w-px', colorMap[color])} />
      <span className={cn('h-2 w-2 rounded-full', colorMap[color])} />
      <span className="mt-1 whitespace-nowrap font-mono text-[10px] text-neutral-500 dark:text-neutral-400">
        {label}
      </span>
    </div>
  );
}

// -----------------------------------------------------------------------------
// Sandwich
// -----------------------------------------------------------------------------

function SandwichTab(): React.ReactElement {
  const { publish } = useToast();
  const [reserveX, setReserveX] = React.useState('1000');
  const [reserveY, setReserveY] = React.useState('2000000');
  const [feeBps, setFeeBps] = React.useState('30');
  const [victimDx, setVictimDx] = React.useState('20');
  const [attackerCap, setAttackerCap] = React.useState('50');
  const [result, setResult] = React.useState<SandwichResponse | null>(null);

  const sim = useMutation({
    mutationFn: () =>
      api.sandwich({
        pool: {
          reserve_x: parseFloat(reserveX),
          reserve_y: parseFloat(reserveY),
          fee_bps: parseInt(feeBps, 10),
        },
        victim_dx: parseFloat(victimDx),
        attacker_capital_x: parseFloat(attackerCap),
      }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Simulation failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const tradeCols: Column<SandwichResponse['trades'][number]>[] = [
    { key: 'actor', header: 'Actor', cell: (r) => <span className="font-mono text-[12px]">{r.actor}</span> },
    { key: 'side', header: 'Side', cell: (r) => <Badge variant="outline" monospace>{r.side}</Badge> },
    { key: 'amount_in', header: 'In', align: 'right', cell: (r) => <span className="font-mono">{formatQty(r.amount_in)}</span> },
    { key: 'amount_out', header: 'Out', align: 'right', cell: (r) => <span className="font-mono">{formatQty(r.amount_out)}</span> },
    { key: 'mid_after', header: 'Mid after', align: 'right', cell: (r) => <span className="font-mono">{formatPrice(r.mid_after)}</span> },
  ];

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Inputs</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="space-y-3">
            <div className="grid grid-cols-3 gap-3">
              <Field id="srx" label="Reserve X" value={reserveX} onChange={setReserveX} />
              <Field id="sry" label="Reserve Y" value={reserveY} onChange={setReserveY} />
              <Field id="sfee" label="Fee (bps)" value={feeBps} onChange={setFeeBps} />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <Field id="vdx" label="Victim Δx" value={victimDx} onChange={setVictimDx} />
              <Field id="acap" label="Attacker capital" value={attackerCap} onChange={setAttackerCap} />
            </div>
            <Button
              size="lg"
              className="w-full"
              data-testid="mev-sandwich-simulate"
              disabled={sim.isPending}
              onClick={() => sim.mutate()}
            >
              {sim.isPending ? 'Simulating…' : 'Simulate sandwich'}
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Outcome</CardTitle>
        </CardHeader>
        <CardContent>
          {result ? (
            <div className="grid grid-cols-2 gap-3">
              <Big
                label="Attacker profit"
                value={formatNumber(result.attacker_profit)}
                intent={result.attacker_profit > 0 ? 'success' : 'neutral'}
              />
              <Big
                label="Victim loss"
                value={formatNumber(result.victim_loss)}
                intent={result.victim_loss > 0 ? 'danger' : 'neutral'}
              />
              <KV label="Victim received" value={formatQty(result.victim_received)} />
            </div>
          ) : (
            <EmptyResult />
          )}
        </CardContent>
      </Card>

      <Card className="lg:col-span-2">
        <CardHeader>
          <CardTitle>Trade sequence</CardTitle>
        </CardHeader>
        <CardContent className="p-0">
          {result ? (
            <DataTable
              rows={result.trades}
              columns={tradeCols}
              rowKey={(_, i) => String(i)}
              bordered={false}
            />
          ) : (
            <Empty title="No simulation yet" description="Click ‘Simulate sandwich’ to populate." size="sm" />
          )}
        </CardContent>
      </Card>
    </div>
  );
}

// -----------------------------------------------------------------------------
// Batch auction
// -----------------------------------------------------------------------------

function BatchAuctionTab(): React.ReactElement {
  const { publish } = useToast();
  const [bids, setBids] = React.useState<BatchOrder[]>([
    { price: 102, qty: 5 },
    { price: 101, qty: 7 },
    { price: 100, qty: 10 },
    { price: 99, qty: 8 },
  ]);
  const [asks, setAsks] = React.useState<BatchOrder[]>([
    { price: 100, qty: 6 },
    { price: 101, qty: 4 },
    { price: 102, qty: 9 },
    { price: 103, qty: 8 },
  ]);
  const [result, setResult] = React.useState<BatchAuctionResponse | null>(null);

  const match = useMutation({
    mutationFn: () => api.batchAuction({ bids, asks }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Auction failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader className="flex-row items-center justify-between gap-2">
          <CardTitle>Bids</CardTitle>
          <Button
            variant="outline"
            size="sm"
            data-testid="mev-add-bid"
            onClick={() => setBids((b) => [...b, { price: 100, qty: 1 }])}
          >
            <Plus className="h-3.5 w-3.5" /> Add bid
          </Button>
        </CardHeader>
        <CardContent className="p-0">
          <OrderEditor rows={bids} onChange={setBids} side="bid" />
        </CardContent>
      </Card>

      <Card>
        <CardHeader className="flex-row items-center justify-between gap-2">
          <CardTitle>Asks</CardTitle>
          <Button
            variant="outline"
            size="sm"
            data-testid="mev-add-ask"
            onClick={() => setAsks((a) => [...a, { price: 100, qty: 1 }])}
          >
            <Plus className="h-3.5 w-3.5" /> Add ask
          </Button>
        </CardHeader>
        <CardContent className="p-0">
          <OrderEditor rows={asks} onChange={setAsks} side="ask" />
        </CardContent>
      </Card>

      <div className="flex flex-col gap-2 lg:col-span-2">
        <Button
          size="lg"
          data-testid="mev-batch-match"
          disabled={match.isPending}
          onClick={() => match.mutate()}
        >
          {match.isPending ? 'Matching…' : 'Match auction'}
        </Button>
      </div>

      {result ? (
        <>
          <Card className="lg:col-span-2">
            <CardHeader>
              <CardTitle>Clearing</CardTitle>
            </CardHeader>
            <CardContent>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-4">
                <Big label="Clearing price" value={formatPrice(result.clearing_price)} />
                <Big label="Matched qty" value={formatQty(result.matched_qty)} />
                <Big label="Surplus" value={formatNumber(result.total_surplus)} />
                <div className="rounded-md border border-neutral-200 px-3 py-3 dark:border-neutral-800">
                  <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
                    Fully CoW matched
                  </p>
                  <div className="mt-2 flex items-center gap-2">
                    <Progress value={result.fully_cow_matched_pct / 100} />
                    <span className="font-mono text-[12px]">
                      {formatPct(result.fully_cow_matched_pct, { signed: false })}
                    </span>
                  </div>
                </div>
              </div>
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Residual bids</CardTitle>
            </CardHeader>
            <CardContent className="p-0">
              <ResidualQuantity qty={result.residual_bids} side="bid" />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Residual asks</CardTitle>
            </CardHeader>
            <CardContent className="p-0">
              <ResidualQuantity qty={result.residual_asks} side="ask" />
            </CardContent>
          </Card>
        </>
      ) : null}
    </div>
  );
}

function OrderEditor({
  rows,
  onChange,
  side,
}: {
  rows: BatchOrder[];
  onChange: (rows: BatchOrder[]) => void;
  side: 'bid' | 'ask';
}): React.ReactElement {
  const update = (idx: number, patch: Partial<BatchOrder>): void =>
    onChange(rows.map((r, i) => (i === idx ? { ...r, ...patch } : r)));
  const remove = (idx: number): void => onChange(rows.filter((_, i) => i !== idx));

  return (
    <table className="w-full text-[13px]">
      <thead>
        <tr className="border-b border-neutral-200 bg-neutral-50/60 text-[10px] uppercase tracking-[0.08em] text-neutral-500 dark:border-neutral-800 dark:bg-neutral-900/30 dark:text-neutral-400">
          <th className="px-3 py-2 text-left font-medium">Price</th>
          <th className="px-3 py-2 text-left font-medium">Qty</th>
          <th className="w-10" />
        </tr>
      </thead>
      <tbody className="divide-y divide-neutral-100 dark:divide-neutral-900">
        {rows.map((row, i) => (
          <tr key={i}>
            <td className="px-3 py-1">
              <Input
                monospace
                data-testid={`mev-${side}-price-${i}`}
                value={String(row.price)}
                onChange={(e) => update(i, { price: parseFloat(e.target.value) || 0 })}
                className={cn(
                  'h-7',
                  side === 'bid' ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400',
                )}
              />
            </td>
            <td className="px-3 py-1">
              <Input
                monospace
                data-testid={`mev-${side}-qty-${i}`}
                value={String(row.qty)}
                onChange={(e) => update(i, { qty: parseFloat(e.target.value) || 0 })}
                className="h-7"
              />
            </td>
            <td className="px-1 py-1 text-right">
              <button
                type="button"
                onClick={() => remove(i)}
                aria-label="Remove row"
                data-testid={`mev-${side}-remove-${i}`}
                className="inline-flex h-7 w-7 items-center justify-center rounded text-neutral-400 transition-colors duration-150 hover:bg-neutral-100 hover:text-red-600 dark:hover:bg-neutral-900"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </td>
          </tr>
        ))}
        {rows.length === 0 ? (
          <tr>
            <td colSpan={3} className="px-3 py-6 text-center text-[12px] text-neutral-400 dark:text-neutral-600">
              No rows. Add one above.
            </td>
          </tr>
        ) : null}
      </tbody>
    </table>
  );
}

function ResidualQuantity({
  qty,
  side,
}: {
  qty: number;
  side: 'bid' | 'ask';
}): React.ReactElement {
  if (qty <= 0) {
    return <Empty title="Fully matched" description="No residual orders on this side." size="sm" />;
  }
  return (
    <div className="p-4">
      <div className="rounded-md border border-neutral-200 px-3 py-3 dark:border-neutral-800">
        <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
          Residual {side === 'bid' ? 'bid' : 'ask'} qty
        </p>
        <p
          className={cn(
            'mt-1 font-mono text-[20px] font-semibold tabular',
            side === 'bid' ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400',
          )}
        >
          {formatQty(qty)}
        </p>
      </div>
    </div>
  );
}

function Progress({ value }: { value: number }): React.ReactElement {
  const pct = Math.max(0, Math.min(1, value)) * 100;
  return (
    <span aria-hidden className="relative inline-block h-1 w-full overflow-hidden rounded-full bg-neutral-200 dark:bg-neutral-800">
      <span
        className="absolute inset-y-0 left-0 bg-neutral-900 dark:bg-neutral-100"
        style={{ width: `${pct}%` }}
      />
    </span>
  );
}

// -----------------------------------------------------------------------------
// shared helpers
// -----------------------------------------------------------------------------

function Field({
  id,
  label,
  value,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (v: string) => void;
}): React.ReactElement {
  return (
    <div className="space-y-1">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        data-testid={`mev-${id}-input`}
        monospace
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </div>
  );
}

function Big({
  label,
  value,
  intent,
}: {
  label: string;
  value: React.ReactNode;
  intent?: 'neutral' | 'success' | 'danger';
}): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-3 dark:border-neutral-800">
      <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </p>
      <p
        className={cn(
          'display mt-1 text-[20px] font-semibold tabular tracking-tight',
          intent === 'danger' && 'text-red-600 dark:text-red-400',
          intent === 'success' && 'text-green-600 dark:text-green-400',
        )}
      >
        {value}
      </p>
    </div>
  );
}

function KV({
  label,
  value,
}: {
  label: string;
  value: React.ReactNode;
}): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-2 dark:border-neutral-800">
      <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </p>
      <p className="mt-1 truncate text-[13px] tabular">{value}</p>
    </div>
  );
}

function EmptyResult(): React.ReactElement {
  return (
    <div className="flex h-32 items-center justify-center text-[12px] text-neutral-400 dark:text-neutral-600">
      Submit the form to compute.
    </div>
  );
}
