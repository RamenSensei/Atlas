import * as React from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import {
  CartesianGrid,
  Line,
  LineChart,
  Tooltip as RTooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { Check } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { useToast } from '@/components/ui/toast';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { ChartFrame } from '@/components/domain/ChartFrame';
import { PageHeader } from '@/components/domain/PageHeader';
import { api, ApiError } from '@/lib/api';
import {
  formatNumber,
  formatPct,
} from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { cn } from '@/lib/cn';
import type { RegretMatchingResponse } from '@/lib/types';

// Matching pennies payoff matrix (player A).
const PENNIES_MATRIX: number[][] = [
  [+1, -1],
  [-1, +1],
];

export function GamesPage(): React.ReactElement {
  useDocumentTitle('Game theory');

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Game theory"
        subtitle="Regret matching, PSRO tournaments, and Cournot equilibria — all run-on-demand."
      />

      <div className="space-y-6">
        <RegretMatchingSection />
        <TournamentSection />
        <CournotSection />
      </div>
    </div>
  );
}

// -----------------------------------------------------------------------------
// 1. Regret matching — matching pennies
// -----------------------------------------------------------------------------

function RegretMatchingSection(): React.ReactElement {
  const { publish } = useToast();
  const [result, setResult] = React.useState<RegretMatchingResponse | null>(null);

  const play = useMutation({
    mutationFn: () =>
      api.regretMatching({
        payoff_matrix: PENNIES_MATRIX,
        steps: 100,
      }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Regret matching failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const regretChart = React.useMemo(() => {
    if (!result) return [];
    return result.regret_history.map((v, i) => ({ step: i + 1, regret: Math.max(v, 1e-6) }));
  }, [result]);

  return (
    <Card>
      <CardHeader className="flex-row items-center justify-between gap-2">
        <div>
          <CardTitle>Regret matching · matching pennies</CardTitle>
          <p className="mt-1 text-[12px] text-neutral-500 dark:text-neutral-400">
            Play 100 self-play steps and watch the average strategy converge to Nash.
          </p>
        </div>
        <Button
          data-testid="games-regret-run"
          onClick={() => play.mutate()}
          disabled={play.isPending}
        >
          {play.isPending ? 'Running…' : 'Run 100 steps'}
        </Button>
      </CardHeader>
      <CardContent>
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-[1fr_300px]">
          {/* Regret curve */}
          <div>
            {result ? (
              <ChartFrame height={256}>
                {({ width, height }) => (
                  <LineChart
                    width={width}
                    height={height}
                    data={regretChart}
                    margin={{ top: 8, right: 12, bottom: 8, left: 8 }}
                  >
                    <CartesianGrid strokeDasharray="2 2" />
                    <XAxis
                      dataKey="step"
                      tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
                    />
                    <YAxis
                      scale="log"
                      domain={['auto', 'auto']}
                      tickFormatter={(v) => (v as number).toFixed(3)}
                      tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
                      width={48}
                    />
                    <RTooltip
                      formatter={(v: unknown) => Number(v ?? 0).toFixed(4)}
                      labelFormatter={(v) => `step ${v}`}
                    />
                    <Line
                      dataKey="regret"
                      type="monotone"
                      stroke="currentColor"
                      strokeWidth={1.5}
                      dot={false}
                      isAnimationActive={false}
                    />
                  </LineChart>
                )}
              </ChartFrame>
            ) : (
              <Empty
                title="No data"
                description="Run 100 steps to see the regret curve."
                size="sm"
              />
            )}
          </div>

          {/* Strategy + exploitability */}
          <div className="flex flex-col gap-4">
            <div className="rounded-md border border-neutral-200 p-4 dark:border-neutral-800">
              <p className="mb-3 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
                Average strategy (player A)
              </p>
              <StrategyBars labels={['Heads', 'Tails']} probs={result?.average_strategy ?? [0.5, 0.5]} />
            </div>
            <div className="rounded-md border border-neutral-200 p-4 dark:border-neutral-800">
              <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
                Exploitability
              </p>
              <div className="mt-1 flex items-baseline gap-2">
                <span className="display text-[26px] font-semibold tabular tracking-tight">
                  <span data-testid="games-regret-exploitability">
                    {result ? formatNumber(result.exploitability, { maximumFractionDigits: 4 }) : '—'}
                  </span>
                </span>
                {result && result.exploitability < 0.01 ? (
                  <Check className="h-4 w-4 text-green-500" aria-label="Near zero" />
                ) : null}
              </div>
              <p className="mt-1 text-[11px] text-neutral-500 dark:text-neutral-400">
                Distance from Nash. ≤ 0.01 is considered ε-Nash.
              </p>
            </div>

            {/* Payoff matrix display */}
            <div className="rounded-md border border-neutral-200 p-4 dark:border-neutral-800">
              <p className="mb-2 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
                Payoff matrix (row plays)
              </p>
              <table className="w-full text-center font-mono text-[12px]">
                <thead>
                  <tr className="text-neutral-500 dark:text-neutral-400">
                    <th />
                    <th>H</th>
                    <th>T</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td className="text-neutral-500 dark:text-neutral-400">H</td>
                    <td className="text-green-600 dark:text-green-400">+1</td>
                    <td className="text-red-600 dark:text-red-400">−1</td>
                  </tr>
                  <tr>
                    <td className="text-neutral-500 dark:text-neutral-400">T</td>
                    <td className="text-red-600 dark:text-red-400">−1</td>
                    <td className="text-green-600 dark:text-green-400">+1</td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

function StrategyBars({
  labels,
  probs,
}: {
  labels: string[];
  probs: number[];
}): React.ReactElement {
  return (
    <ul className="space-y-2">
      {labels.map((l, i) => {
        const p = probs[i] ?? 0;
        return (
          <li key={l} className="flex items-center gap-3 text-[12px]">
            <span className="w-12 font-mono text-neutral-700 dark:text-neutral-300">{l}</span>
            <span className="relative h-1.5 flex-1 overflow-hidden rounded-full bg-neutral-200 dark:bg-neutral-800">
              <span
                className="absolute inset-y-0 left-0 bg-neutral-900 dark:bg-neutral-100"
                style={{ width: `${Math.max(0, Math.min(1, p)) * 100}%` }}
              />
            </span>
            <span className="w-16 text-right font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
              {formatPct(p * 100, { signed: false })}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

// -----------------------------------------------------------------------------
// 2. Tournament (PSRO sample)
// -----------------------------------------------------------------------------

function TournamentSection(): React.ReactElement {
  const tourn = useQuery({
    queryKey: ['tournament-sample'],
    queryFn: ({ signal }) => api.tournamentSample({ signal }),
  });

  if (tourn.isLoading) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Tournament results (PSRO sample)</CardTitle>
        </CardHeader>
        <CardContent>
          <Skeleton className="h-64" />
        </CardContent>
      </Card>
    );
  }

  const data = tourn.data;
  if (!data) {
    return (
      <Card>
        <CardHeader>
          <CardTitle>Tournament results (PSRO sample)</CardTitle>
        </CardHeader>
        <CardContent>
          <Empty
            title="No tournament data"
            description="The PSRO sample endpoint did not return data."
            size="sm"
          />
        </CardContent>
      </Card>
    );
  }

  // Compute color domain from absolute max value for symmetric scaling.
  const absMax =
    Math.max(...data.matrix.flat().map((v) => Math.abs(v))) || 1;

  return (
    <Card>
      <CardHeader>
        <CardTitle>Tournament results · PSRO sample</CardTitle>
        <p className="mt-1 text-[12px] text-neutral-500 dark:text-neutral-400">
          Row plays as the maximizing player; positive entries are row wins.
        </p>
      </CardHeader>
      <CardContent>
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-[1fr_280px]">
          <div className="overflow-x-auto">
            <table className="w-full border-separate border-spacing-0 font-mono text-[12px]">
              <thead>
                <tr>
                  <th className="border-b border-neutral-200 px-2 py-1 dark:border-neutral-800" />
                  {data.agents.map((a) => (
                    <th
                      key={a}
                      className="border-b border-neutral-200 px-2 py-1 text-center font-medium uppercase tracking-[0.05em] text-neutral-500 dark:border-neutral-800 dark:text-neutral-400"
                    >
                      {a}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {data.matrix.map((row, i) => (
                  <tr key={i}>
                    <td className="border-b border-neutral-200 px-2 py-1 text-center font-medium uppercase tracking-[0.05em] text-neutral-500 dark:border-neutral-800 dark:text-neutral-400">
                      {data.agents[i]}
                    </td>
                    {row.map((cell, j) => {
                      const norm = cell / absMax;
                      const bg =
                        norm > 0
                          ? `rgba(34, 197, 94, ${Math.abs(norm) * 0.22})`
                          : norm < 0
                          ? `rgba(239, 68, 68, ${Math.abs(norm) * 0.22})`
                          : undefined;
                      return (
                        <td
                          key={j}
                          style={{ backgroundColor: bg }}
                          className={cn(
                            'border-b border-neutral-200 px-2 py-1 text-center tabular dark:border-neutral-800',
                            cell > 0 ? 'text-green-700 dark:text-green-400' : cell < 0 ? 'text-red-700 dark:text-red-400' : 'text-neutral-500',
                          )}
                        >
                          {cell.toFixed(2)}
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <div className="rounded-md border border-neutral-200 p-4 dark:border-neutral-800">
            <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
              Meta-Nash mixture
            </p>
            <StrategyBars labels={data.agents} probs={data.meta_nash} />
            <p className="mt-4 text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
              Exploitability
            </p>
            <p className="display mt-1 text-[20px] font-semibold tabular tracking-tight">
              {formatNumber(data.exploitability, { maximumFractionDigits: 4 })}
            </p>
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

// -----------------------------------------------------------------------------
// 3. Cournot
// -----------------------------------------------------------------------------

function CournotSection(): React.ReactElement {
  // Static description; the equilibrium per N is a closed form, so we render it locally.
  // q*_i = (a - c) / ((N+1) * b)   with a, b, c the demand/supply constants.
  const a = 100;
  const b = 1;
  const c = 10;
  const points = React.useMemo(() => {
    return Array.from({ length: 19 }, (_, i) => {
      const N = i + 2;
      return { N, q: (a - c) / ((N + 1) * b) };
    });
  }, []);

  return (
    <Card>
      <CardHeader>
        <CardTitle>Cournot N-player equilibrium</CardTitle>
        <p className="mt-1 max-w-xl text-[12px] text-neutral-500 dark:text-neutral-400">
          For inverse demand p = {a} − {b}·Q and constant marginal cost c = {c}, each firm produces
          q*ᵢ = (a − c) / ((N+1)·b). As N grows, the equilibrium quantity per firm shrinks
          monotonically toward perfect competition.
        </p>
      </CardHeader>
      <CardContent>
        <ChartFrame height={288}>
          {({ width, height }) => (
            <LineChart
              width={width}
              height={height}
              data={points}
              margin={{ top: 8, right: 24, bottom: 8, left: 8 }}
            >
              <CartesianGrid strokeDasharray="2 2" />
              <XAxis
                dataKey="N"
                tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
                label={{ value: 'N (players)', position: 'insideBottom', offset: -2, fontSize: 10 }}
              />
              <YAxis
                tick={{ fontSize: 10, fill: 'currentColor', opacity: 0.6 }}
                width={48}
              />
              <RTooltip
                formatter={(v: unknown) => Number(v ?? 0).toFixed(2)}
                labelFormatter={(v) => `N = ${v}`}
              />
              <Line
                dataKey="q"
                stroke="currentColor"
                strokeWidth={1.5}
                dot={{ r: 2, fill: 'currentColor' }}
                isAnimationActive={false}
              />
            </LineChart>
          )}
        </ChartFrame>
        <div className="mt-4 flex items-center gap-3">
          <Badge variant="outline" monospace>
            q*₂ = {points[0]?.q.toFixed(2)}
          </Badge>
          <Badge variant="outline" monospace>
            q*₁₀ = {points[8]?.q.toFixed(2)}
          </Badge>
          <Badge variant="outline" monospace>
            q*₂₀ = {points[18]?.q.toFixed(2)}
          </Badge>
        </div>
      </CardContent>
    </Card>
  );
}
