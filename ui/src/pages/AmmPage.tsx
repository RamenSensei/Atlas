import * as React from 'react';
import { useMutation } from '@tanstack/react-query';
import {
  Area,
  AreaChart,
  CartesianGrid,
  Line,
  LineChart,
  ReferenceDot,
  Tooltip as RTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { ArrowLeftRight, Check, Sigma, X } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Slider } from '@/components/ui/slider';
import { Badge } from '@/components/ui/badge';
import { useToast } from '@/components/ui/toast';
import { ChartFrame } from '@/components/domain/ChartFrame';
import { PageHeader } from '@/components/domain/PageHeader';
import { api, ApiError } from '@/lib/api';
import {
  formatBps,
  formatNumber,
  formatPct,
  formatPrice,
  formatQty,
} from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { cn } from '@/lib/cn';
import type {
  AmmLpIlResponse,
  AmmSide,
  AmmV2SwapResponse,
  AmmV3SwapResponse,
} from '@/lib/types';

export function AmmPage(): React.ReactElement {
  useDocumentTitle('AMM');
  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Automated market makers"
        subtitle="Simulate constant-product, concentrated liquidity, and impermanent-loss scenarios."
      />
      <Tabs defaultValue="v2">
        <TabsList>
          <TabsTrigger value="v2" data-testid="amm-tab-v2">
            V2 (constant product)
          </TabsTrigger>
          <TabsTrigger value="v3" data-testid="amm-tab-v3">
            V3 (concentrated)
          </TabsTrigger>
          <TabsTrigger value="lp" data-testid="amm-tab-lp">
            LP / Impermanent loss
          </TabsTrigger>
        </TabsList>
        <TabsContent value="v2">
          <V2Tab />
        </TabsContent>
        <TabsContent value="v3">
          <V3Tab />
        </TabsContent>
        <TabsContent value="lp">
          <LpTab />
        </TabsContent>
      </Tabs>
    </div>
  );
}

// -----------------------------------------------------------------------------
// V2: constant product
// -----------------------------------------------------------------------------

function V2Tab(): React.ReactElement {
  const { publish } = useToast();
  const [reserveX, setReserveX] = React.useState<string>('1000');
  const [reserveY, setReserveY] = React.useState<string>('2000000');
  const [feeBps, setFeeBps] = React.useState<number>(30);
  const [amountIn, setAmountIn] = React.useState<string>('10');
  const [side, setSide] = React.useState<AmmSide>('x_for_y');
  const [result, setResult] = React.useState<AmmV2SwapResponse | null>(null);

  const rx = parseFloat(reserveX);
  const ry = parseFloat(reserveY);
  const amt = parseFloat(amountIn);
  const valid = Number.isFinite(rx) && rx > 0 && Number.isFinite(ry) && ry > 0 && Number.isFinite(amt) && amt > 0;

  const swap = useMutation({
    mutationFn: () =>
      api.ammV2Swap({
        reserve_x: rx,
        reserve_y: ry,
        fee_bps: feeBps,
        amount_in: amt,
        side,
      }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Swap failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Inputs</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3">
              <Field
                id="rx"
                label="Reserve X"
                value={reserveX}
                onChange={setReserveX}
                placeholder="1000"
              />
              <Field
                id="ry"
                label="Reserve Y"
                value={reserveY}
                onChange={setReserveY}
                placeholder="2000000"
              />
            </div>
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <Label htmlFor="fee">Fee</Label>
                <span className="font-mono text-[12px] text-neutral-500 dark:text-neutral-400">
                  {feeBps} bps
                </span>
              </div>
              <Slider
                id="fee"
                data-testid="amm-v2-fee"
                min={0}
                max={300}
                step={1}
                value={[feeBps]}
                onValueChange={(v) => setFeeBps(v[0] ?? 0)}
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <Field
                id="amount"
                label="Amount in"
                value={amountIn}
                onChange={setAmountIn}
                placeholder="10"
              />
              <div>
                <Label>Direction</Label>
                <div className="mt-1 grid grid-cols-2 gap-2">
                  <SideToggle
                    active={side === 'x_for_y'}
                    onClick={() => setSide('x_for_y')}
                    testId="amm-v2-side-x-for-y"
                  >
                    X → Y
                  </SideToggle>
                  <SideToggle
                    active={side === 'y_for_x'}
                    onClick={() => setSide('y_for_x')}
                    testId="amm-v2-side-y-for-x"
                  >
                    Y → X
                  </SideToggle>
                </div>
              </div>
            </div>
            <Button
              size="lg"
              className="w-full"
              data-testid="amm-v2-simulate"
              disabled={!valid || swap.isPending}
              onClick={() => swap.mutate()}
            >
              {swap.isPending ? 'Simulating…' : 'Simulate swap'}
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Result</CardTitle>
        </CardHeader>
        <CardContent>
          {result ? (
            <div className="space-y-3">
              <div className="grid grid-cols-2 gap-3">
                <Big label="Amount out" value={formatQty(result.amount_out)} />
                <Big
                  label="Price impact"
                  value={formatBps(result.price_impact_bps)}
                  intent={
                    Math.abs(result.price_impact_bps) > 100 ? 'danger' : 'neutral'
                  }
                />
              </div>
              <div className="grid grid-cols-2 gap-3">
                <KV label="Effective price" value={formatPrice(result.effective_price)} />
                <KV label="Mid before / after" value={`${formatPrice(result.mid_before)} → ${formatPrice(result.mid_after)}`} />
              </div>
              <div className="grid grid-cols-2 gap-3">
                <KV label="Reserve X (new)" value={formatNumber(result.new_reserve_x)} />
                <KV label="Reserve Y (new)" value={formatNumber(result.new_reserve_y)} />
              </div>
              <div className="flex items-center justify-between rounded-md border border-neutral-200 px-3 py-2 dark:border-neutral-800">
                <div className="text-[11px] uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
                  K before / after
                </div>
                <div className="flex items-center gap-2 font-mono text-[12px]">
                  <span className="text-neutral-700 dark:text-neutral-300">
                    {formatNumber(result.k_before, { maximumSignificantDigits: 6 })}
                  </span>
                  <span className="text-neutral-400 dark:text-neutral-500">→</span>
                  <span className="text-neutral-900 dark:text-neutral-100">
                    {formatNumber(result.k_after, { maximumSignificantDigits: 6 })}
                  </span>
                  {result.k_after >= result.k_before ? (
                    <Check className="h-3.5 w-3.5 text-green-500" aria-label="K is non-decreasing" />
                  ) : (
                    <X className="h-3.5 w-3.5 text-red-500" aria-label="K decreased" />
                  )}
                </div>
              </div>
            </div>
          ) : (
            <EmptyResult />
          )}
        </CardContent>
      </Card>

      {/* Curve */}
      <Card className="lg:col-span-2">
        <CardHeader>
          <CardTitle>Bonding curve</CardTitle>
        </CardHeader>
        <CardContent>
          <CurveChart
            reserveX={rx}
            reserveY={ry}
            newReserveX={result?.new_reserve_x}
            newReserveY={result?.new_reserve_y}
          />
        </CardContent>
      </Card>
    </div>
  );
}

function CurveChart({
  reserveX,
  reserveY,
  newReserveX,
  newReserveY,
}: {
  reserveX: number;
  reserveY: number;
  newReserveX?: number;
  newReserveY?: number;
}): React.ReactElement {
  if (!Number.isFinite(reserveX) || !Number.isFinite(reserveY) || reserveX <= 0 || reserveY <= 0) {
    return (
      <div className="flex h-72 items-center justify-center text-[12px] text-neutral-400 dark:text-neutral-600">
        Enter valid reserves to render the curve.
      </div>
    );
  }
  const K = reserveX * reserveY;
  const start = reserveX * 0.3;
  const end = reserveX * 2.5;
  const points = Array.from({ length: 80 }, (_, i) => {
    const x = start + ((end - start) * i) / 79;
    return { x, y: K / x };
  });

  return (
    <div>
      <ChartFrame height={288}>
        {({ width, height }) => (
          <AreaChart
            width={width}
            height={height}
            data={points}
            margin={{ top: 12, right: 24, bottom: 8, left: 8 }}
          >
            <defs>
              <linearGradient id="bondingGrad" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="currentColor" stopOpacity={0.16} />
                <stop offset="100%" stopColor="currentColor" stopOpacity={0} />
              </linearGradient>
            </defs>
            <CartesianGrid strokeDasharray="2 2" />
            <XAxis
              dataKey="x"
              tickFormatter={(v) => formatNumber(v as number)}
              tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
            />
            <YAxis
              tickFormatter={(v) => formatNumber(v as number)}
              tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
              width={64}
            />
            <RTooltip
              formatter={(v: unknown) => formatNumber(Number(v ?? 0))}
              labelFormatter={(v) => `x = ${formatNumber(v as number)}`}
            />
            <Area
              type="monotone"
              dataKey="y"
              stroke="currentColor"
              strokeWidth={1.4}
              fill="url(#bondingGrad)"
              isAnimationActive={false}
            />
            <ReferenceDot
              x={reserveX}
              y={reserveY}
              r={3.5}
              fill="#22c55e"
              stroke="white"
              strokeWidth={1.5}
            />
            {newReserveX != null && newReserveY != null ? (
              <ReferenceDot
                x={newReserveX}
                y={newReserveY}
                r={3.5}
                fill="#ef4444"
                stroke="white"
                strokeWidth={1.5}
              />
            ) : null}
          </AreaChart>
        )}
      </ChartFrame>
      <div className="mt-2 flex items-center justify-center gap-4 text-[11px] text-neutral-500 dark:text-neutral-400">
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2 w-2 rounded-full bg-green-500" /> before
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2 w-2 rounded-full bg-red-500" /> after
        </span>
      </div>
    </div>
  );
}

// -----------------------------------------------------------------------------
// V3: concentrated liquidity (input panel + simple depth viz)
// -----------------------------------------------------------------------------

function V3Tab(): React.ReactElement {
  const { publish } = useToast();
  const [sqrtP, setSqrtP] = React.useState<string>('79228162514264337593543950336'); // 1.0 in Q64.96
  const [liquidity, setLiquidity] = React.useState<string>('1000000');
  const [tickCurrent, setTickCurrent] = React.useState<string>('0');
  const [tickLower, setTickLower] = React.useState<string>('-1000');
  const [tickUpper, setTickUpper] = React.useState<string>('1000');
  const [feeBps, setFeeBps] = React.useState<number>(30);
  const [amountIn, setAmountIn] = React.useState<string>('1000');
  const [side, setSide] = React.useState<AmmSide>('x_for_y');
  const [result, setResult] = React.useState<AmmV3SwapResponse | null>(null);

  const swap = useMutation({
    mutationFn: () =>
      api.ammV3Swap({
        sqrt_p_x96: sqrtP,
        liquidity,
        tick_current: parseInt(tickCurrent, 10),
        tick_lower: parseInt(tickLower, 10),
        tick_upper: parseInt(tickUpper, 10),
        fee_bps: feeBps,
        amount_in: parseFloat(amountIn),
        side,
      }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Swap failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Inputs</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="space-y-3">
            <Field
              id="sqrtp"
              label="sqrt_p_x96"
              value={sqrtP}
              onChange={setSqrtP}
              placeholder="…Q64.96"
            />
            <div className="grid grid-cols-2 gap-3">
              <Field id="liq" label="Liquidity" value={liquidity} onChange={setLiquidity} />
              <Field
                id="tickC"
                label="Tick current"
                value={tickCurrent}
                onChange={setTickCurrent}
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <Field id="tickL" label="Tick lower" value={tickLower} onChange={setTickLower} />
              <Field id="tickU" label="Tick upper" value={tickUpper} onChange={setTickUpper} />
            </div>
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <Label htmlFor="v3fee">Fee</Label>
                <span className="font-mono text-[12px] text-neutral-500 dark:text-neutral-400">
                  {feeBps} bps
                </span>
              </div>
              <Slider
                id="v3fee"
                data-testid="amm-v3-fee"
                min={0}
                max={300}
                step={1}
                value={[feeBps]}
                onValueChange={(v) => setFeeBps(v[0] ?? 0)}
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <Field id="v3amt" label="Amount in" value={amountIn} onChange={setAmountIn} />
              <div>
                <Label>Direction</Label>
                <div className="mt-1 grid grid-cols-2 gap-2">
                  <SideToggle
                    active={side === 'x_for_y'}
                    onClick={() => setSide('x_for_y')}
                    testId="amm-v3-side-x-for-y"
                  >
                    X → Y
                  </SideToggle>
                  <SideToggle
                    active={side === 'y_for_x'}
                    onClick={() => setSide('y_for_x')}
                    testId="amm-v3-side-y-for-x"
                  >
                    Y → X
                  </SideToggle>
                </div>
              </div>
            </div>
            <Button
              size="lg"
              className="w-full"
              data-testid="amm-v3-simulate"
              disabled={swap.isPending}
              onClick={() => swap.mutate()}
            >
              {swap.isPending ? 'Simulating…' : 'Simulate swap'}
            </Button>
          </div>
        </CardContent>
      </Card>

      <div className="space-y-4">
        <Card>
          <CardHeader>
            <CardTitle>Result</CardTitle>
          </CardHeader>
          <CardContent>
            {result ? (
              <div className="grid grid-cols-2 gap-3">
                <Big label="Amount out" value={formatQty(result.amount_out)} />
                <Big label="Price impact" value={formatBps(result.price_impact_bps)} />
                <KV label="New tick" value={String(result.new_tick)} />
                <KV label="Ticks crossed" value={String(result.ticks_crossed)} />
                <KV
                  label="Effective price"
                  value={formatPrice(result.effective_price)}
                />
                <KV
                  label="New sqrt_p"
                  value={String(result.new_sqrt_p_x96)}
                  mono
                />
              </div>
            ) : (
              <EmptyResult />
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Range overview</CardTitle>
          </CardHeader>
          <CardContent>
            <V3RangeViz
              tickLower={parseInt(tickLower, 10)}
              tickUpper={parseInt(tickUpper, 10)}
              tickCurrent={parseInt(tickCurrent, 10)}
              newTick={result?.new_tick}
            />
          </CardContent>
        </Card>
      </div>
    </div>
  );
}

function V3RangeViz({
  tickLower,
  tickUpper,
  tickCurrent,
  newTick,
}: {
  tickLower: number;
  tickUpper: number;
  tickCurrent: number;
  newTick?: number;
}): React.ReactElement {
  if (!Number.isFinite(tickLower) || !Number.isFinite(tickUpper) || tickUpper <= tickLower) {
    return (
      <div className="flex h-32 items-center justify-center text-[12px] text-neutral-400 dark:text-neutral-600">
        Provide a valid tick range.
      </div>
    );
  }
  const span = tickUpper - tickLower;
  const cur = Math.max(0, Math.min(1, (tickCurrent - tickLower) / span));
  const nxt = newTick != null ? Math.max(0, Math.min(1, (newTick - tickLower) / span)) : null;
  return (
    <div className="space-y-3">
      <div className="relative h-12 rounded-md border border-neutral-200 bg-neutral-50 dark:border-neutral-800 dark:bg-neutral-900">
        <div className="absolute inset-y-0 left-0 right-0 m-1 rounded bg-neutral-200/50 dark:bg-neutral-800/60" />
        <div
          className="absolute inset-y-0 w-px bg-green-500"
          style={{ left: `${cur * 100}%` }}
          aria-label="Current tick"
        />
        {nxt != null ? (
          <div
            className="absolute inset-y-0 w-px bg-red-500"
            style={{ left: `${nxt * 100}%` }}
            aria-label="Post-swap tick"
          />
        ) : null}
      </div>
      <div className="flex items-center justify-between font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
        <span>tickLower = {tickLower}</span>
        <span>current = {tickCurrent}</span>
        <span>tickUpper = {tickUpper}</span>
      </div>
    </div>
  );
}

// -----------------------------------------------------------------------------
// LP / IL
// -----------------------------------------------------------------------------

function LpTab(): React.ReactElement {
  const { publish } = useToast();
  const [priceT0, setPriceT0] = React.useState<string>('2000');
  const [priceT1, setPriceT1] = React.useState<string>('3000');
  const [result, setResult] = React.useState<AmmLpIlResponse | null>(null);
  const [curve, setCurve] = React.useState<{ ratio: number; lp: number; hodl: number }[]>([]);

  const il = useMutation({
    mutationFn: () =>
      api.ammLpIl({ price_t0: parseFloat(priceT0), price_t1: parseFloat(priceT1) }),
    onSuccess: (data) => {
      setResult(data);
      // Build a curve client-side using the closed-form IL formula.
      //  LP_value(r) = 2 * sqrt(r), HODL_value(r) = 1 + r — both unitized at r=1.
      const ratios = Array.from({ length: 41 }, (_, i) => 0.1 * Math.pow(100, i / 40)); // 0.1× to 10×
      const points = ratios.map((r) => ({
        ratio: r,
        lp: 2 * Math.sqrt(r),
        hodl: 1 + r,
      }));
      setCurve(points);
    },
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'IL calculation failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Inputs</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <Field id="p0" label="Price t₀" value={priceT0} onChange={setPriceT0} placeholder="2000" />
              <Field id="p1" label="Price t₁" value={priceT1} onChange={setPriceT1} placeholder="3000" />
            </div>
            <RatioSlider
              p0={parseFloat(priceT0)}
              p1={parseFloat(priceT1)}
              onChange={(p1) => setPriceT1(String(p1.toFixed(2)))}
            />
            <Button
              size="lg"
              className="w-full"
              data-testid="amm-lp-compute"
              disabled={il.isPending}
              onClick={() => il.mutate()}
            >
              {il.isPending ? 'Computing…' : 'Compute IL'}
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Result</CardTitle>
        </CardHeader>
        <CardContent>
          {result ? (
            <div className="grid grid-cols-2 gap-3">
              <Big
                label="Impermanent loss"
                value={formatPct(result.il_pct * 100)}
                intent={result.il_pct < 0 ? 'danger' : 'neutral'}
              />
              <KV label="LP value" value={formatNumber(result.value_lp_quote)} />
              <KV label="HODL value" value={formatNumber(result.value_hodl_quote)} />
              <KV
                label="LP vs HODL"
                value={formatPct(
                  ((result.value_lp_quote - result.value_hodl_quote) / result.value_hodl_quote) * 100,
                )}
              />
            </div>
          ) : (
            <EmptyResult icon={<Sigma className="h-4 w-4" />} />
          )}
        </CardContent>
      </Card>

      <Card className="lg:col-span-2">
        <CardHeader>
          <CardTitle>LP vs HODL across price ratios</CardTitle>
        </CardHeader>
        <CardContent>
          {curve.length > 0 ? (
            <div>
              <ChartFrame height={288}>
                {({ width, height }) => (
                  <LineChart
                    width={width}
                    height={height}
                    data={curve}
                    margin={{ top: 12, right: 24, bottom: 8, left: 8 }}
                  >
                    <CartesianGrid strokeDasharray="2 2" />
                    <XAxis
                      dataKey="ratio"
                      type="number"
                      scale="log"
                      domain={['auto', 'auto']}
                      tickFormatter={(v) => `${(v as number).toFixed(2)}×`}
                      tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
                    />
                    <YAxis
                      tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
                      width={48}
                    />
                    <RTooltip
                      formatter={(v: unknown, name) => [
                        Number(v ?? 0).toFixed(3),
                        String(name).toUpperCase(),
                      ]}
                      labelFormatter={(v) => `ratio ${(v as number).toFixed(2)}×`}
                    />
                    <Line
                      dataKey="lp"
                      type="monotone"
                      stroke="#22c55e"
                      strokeWidth={1.5}
                      dot={false}
                      isAnimationActive={false}
                    />
                    <Line
                      dataKey="hodl"
                      type="monotone"
                      stroke="currentColor"
                      strokeOpacity={0.6}
                      strokeDasharray="3 3"
                      strokeWidth={1.5}
                      dot={false}
                      isAnimationActive={false}
                    />
                  </LineChart>
                )}
              </ChartFrame>
              <div className="mt-2 flex items-center justify-center gap-4 text-[11px] text-neutral-500 dark:text-neutral-400">
                <span className="inline-flex items-center gap-1.5">
                  <span className="h-0.5 w-3 bg-green-500" /> LP
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <span className="h-0.5 w-3 border-t border-dashed border-current opacity-60" />
                  HODL
                </span>
              </div>
            </div>
          ) : (
            <EmptyResult />
          )}
        </CardContent>
      </Card>
    </div>
  );
}

function RatioSlider({
  p0,
  p1,
  onChange,
}: {
  p0: number;
  p1: number;
  onChange: (p1: number) => void;
}): React.ReactElement {
  // Slider expresses ratio in log space: -1 = 0.1×, 0 = 1×, 1 = 10×.
  const ratio = Number.isFinite(p1 / p0) ? p1 / p0 : 1;
  const log = Math.log10(Math.max(0.1, Math.min(10, ratio)));
  return (
    <div>
      <div className="flex items-center justify-between">
        <Label>Price ratio</Label>
        <span className="font-mono text-[12px] text-neutral-500 dark:text-neutral-400">
          {ratio.toFixed(2)}×
        </span>
      </div>
      <Slider
        className="mt-2"
        data-testid="amm-lp-ratio"
        min={-1}
        max={1}
        step={0.01}
        value={[log]}
        onValueChange={(v) => {
          const lg = v[0] ?? 0;
          onChange(p0 * Math.pow(10, lg));
        }}
      />
    </div>
  );
}

// -----------------------------------------------------------------------------
// Shared bits
// -----------------------------------------------------------------------------

function Field({
  id,
  label,
  value,
  onChange,
  placeholder,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
}): React.ReactElement {
  return (
    <div className="space-y-1">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        data-testid={`amm-${id}-input`}
        monospace
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
      />
    </div>
  );
}

function SideToggle({
  active,
  onClick,
  testId,
  children,
}: {
  active: boolean;
  onClick: () => void;
  testId?: string;
  children: React.ReactNode;
}): React.ReactElement {
  return (
    <button
      type="button"
      onClick={onClick}
      data-testid={testId}
      aria-pressed={active}
      className={cn(
        'inline-flex h-9 items-center justify-center gap-1 rounded-md border text-[12px] font-medium uppercase tracking-[0.05em] transition-colors duration-150',
        active
          ? 'border-neutral-900 bg-neutral-900 text-white dark:border-neutral-100 dark:bg-neutral-100 dark:text-neutral-950'
          : 'border-neutral-200 bg-white text-neutral-600 hover:bg-neutral-50 dark:border-neutral-800 dark:bg-neutral-950 dark:text-neutral-400 dark:hover:bg-neutral-900',
      )}
    >
      <ArrowLeftRight className="h-3 w-3" />
      {children}
    </button>
  );
}

function Big({
  label,
  value,
  intent,
}: {
  label: string;
  value: React.ReactNode;
  intent?: 'neutral' | 'danger' | 'success';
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
  mono,
}: {
  label: string;
  value: React.ReactNode;
  mono?: boolean;
}): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-2 dark:border-neutral-800">
      <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </p>
      <p
        className={cn(
          'mt-1 truncate text-[13px]',
          mono ? 'font-mono text-[11px]' : 'tabular',
        )}
      >
        {value}
      </p>
    </div>
  );
}

function EmptyResult({ icon }: { icon?: React.ReactNode }): React.ReactElement {
  return (
    <div className="flex h-32 flex-col items-center justify-center gap-2 text-[12px] text-neutral-400 dark:text-neutral-600">
      {icon ? icon : <Badge variant="outline">awaiting input</Badge>}
      <span>Submit the form to compute.</span>
    </div>
  );
}
