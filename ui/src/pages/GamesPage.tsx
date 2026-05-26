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
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useToast } from '@/components/ui/toast';
import { Empty } from '@/components/ui/empty';
import { Skeleton } from '@/components/ui/skeleton';
import { ChartFrame } from '@/components/domain/ChartFrame';
import { PageHeader } from '@/components/domain/PageHeader';
import { QuantResearchPanel } from '@/components/domain/QuantResearchPanel';
import { api, ApiError } from '@/lib/api';
import {
  formatNumber,
  formatPct,
} from '@/lib/format';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';
import { cn } from '@/lib/cn';
import type { CournotEquilibriumResponse, RegretMatchingResponse } from '@/lib/types';

const MATRIX_PRESETS = {
  pennies: {
    title: 'Matching pennies',
    labels: ['Heads', 'Tails'],
    matrix: [
      [1, -1],
      [-1, 1],
    ],
  },
  rps: {
    title: 'Rock paper scissors',
    labels: ['Rock', 'Paper', 'Scissors'],
    matrix: [
      [0, -1, 1],
      [1, 0, -1],
      [-1, 1, 0],
    ],
  },
  coordination: {
    title: 'Coordination',
    labels: ['A', 'B'],
    matrix: [
      [2, 0],
      [0, 1],
    ],
  },
} as const;

type MatrixPreset = keyof typeof MATRIX_PRESETS;
type OpponentMode = 'self_play' | 'uniform' | 'best_response';

export function GamesPage(): React.ReactElement {
  useDocumentTitle('Game theory');

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader
        title="Game theory"
        subtitle="Regret matching, PSRO tournaments, and Cournot equilibria — all run-on-demand."
      />

      <div className="space-y-6">
        <QuantResearchPanel symbol="BTC-USD" />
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
  const [preset, setPreset] = React.useState<MatrixPreset>('pennies');
  const [opponent, setOpponent] = React.useState<OpponentMode>('self_play');
  const [steps, setSteps] = React.useState<string>('100');
  const selected = MATRIX_PRESETS[preset];
  const stepCount = parseInt(steps, 10);
  const stepsValid = Number.isFinite(stepCount) && stepCount > 0 && stepCount <= 200_000;

  const play = useMutation({
    mutationFn: () =>
      api.regretMatching({
        payoff_matrix: selected.matrix.map((row) => [...row]),
        steps: stepCount,
        ...(opponent === 'self_play' ? {} : { opponent_strategy: opponent }),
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
      <CardHeader>
        <div>
          <CardTitle>Regret matching · {selected.title}</CardTitle>
          <p className="mt-1 text-[12px] text-neutral-500 dark:text-neutral-400">
            Run self-play, uniform-opponent, or adversarial best-response loops against selectable payoff matrices.
          </p>
        </div>
      </CardHeader>
      <CardContent>
        <div className="mb-5 grid grid-cols-1 gap-3 lg:grid-cols-[220px_1fr_1fr_auto]">
          <div className="space-y-1">
            <Label htmlFor="games-steps">Steps</Label>
            <Input
              id="games-steps"
              data-testid="games-steps"
              type="number"
              min={1}
              max={200000}
              monospace
              value={steps}
              invalid={steps.length > 0 && !stepsValid}
              onChange={(e) => setSteps(e.target.value)}
            />
          </div>
          <SegmentedGroup label="Matrix">
            {(Object.keys(MATRIX_PRESETS) as MatrixPreset[]).map((key) => (
              <Button
                key={key}
                size="sm"
                variant={preset === key ? 'default' : 'outline'}
                data-testid={`games-matrix-${key}`}
                aria-pressed={preset === key}
                onClick={() => {
                  setPreset(key);
                  setResult(null);
                }}
              >
                {MATRIX_PRESETS[key].title}
              </Button>
            ))}
          </SegmentedGroup>
          <SegmentedGroup label="Opponent">
            {[
              ['self_play', 'Self-play'],
              ['uniform', 'Uniform'],
              ['best_response', 'Best response'],
            ].map(([value, label]) => (
              <Button
                key={value}
                size="sm"
                variant={opponent === value ? 'default' : 'outline'}
                data-testid={`games-opponent-${value.replace('_', '-')}`}
                aria-pressed={opponent === value}
                onClick={() => {
                  setOpponent(value as OpponentMode);
                  setResult(null);
                }}
              >
                {label}
              </Button>
            ))}
          </SegmentedGroup>
          <div className="flex items-end">
            <Button
              className="w-full lg:w-auto"
              data-testid="games-regret-run"
              onClick={() => play.mutate()}
              disabled={!stepsValid || play.isPending}
            >
              {play.isPending ? 'Running…' : 'Run'}
            </Button>
          </div>
        </div>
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
                description="Run the selected game to see the regret curve."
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
              <StrategyBars
                labels={[...selected.labels]}
                probs={result?.average_strategy ?? selected.labels.map(() => 1 / selected.labels.length)}
              />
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
                    {selected.labels.map((label) => (
                      <th key={label}>{label}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {selected.matrix.map((row, i) => (
                    <tr key={selected.labels[i] ?? i}>
                      <td className="text-neutral-500 dark:text-neutral-400">
                        {selected.labels[i]}
                      </td>
                      {row.map((cell, j) => (
                        <td
                          key={j}
                          className={cn(
                            cell > 0
                              ? 'text-green-600 dark:text-green-400'
                              : cell < 0
                              ? 'text-red-600 dark:text-red-400'
                              : 'text-neutral-500 dark:text-neutral-400',
                          )}
                        >
                          {cell > 0 ? '+' : ''}
                          {cell}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

function SegmentedGroup({
  label,
  children,
}: {
  label: string;
  children: React.ReactNode;
}): React.ReactElement {
  return (
    <div className="space-y-1">
      <p className="text-[12px] font-medium text-neutral-700 dark:text-neutral-300">{label}</p>
      <div className="flex flex-wrap gap-2">{children}</div>
    </div>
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
  const { publish } = useToast();
  const [a, setA] = React.useState('100');
  const [b, setB] = React.useState('1');
  const [c, setC] = React.useState('10');
  const [players, setPlayers] = React.useState('2');
  const [maxPlayers, setMaxPlayers] = React.useState('20');
  const [result, setResult] = React.useState<CournotEquilibriumResponse | null>(null);

  const aNum = parseFloat(a);
  const bNum = parseFloat(b);
  const cNum = parseFloat(c);
  const playersNum = parseInt(players, 10);
  const maxPlayersNum = parseInt(maxPlayers, 10);
  const valid =
    Number.isFinite(aNum) &&
    aNum > 0 &&
    Number.isFinite(bNum) &&
    bNum > 0 &&
    Number.isFinite(cNum) &&
    cNum >= 0 &&
    Number.isFinite(playersNum) &&
    playersNum >= 2 &&
    playersNum <= 500 &&
    Number.isFinite(maxPlayersNum) &&
    maxPlayersNum >= playersNum &&
    maxPlayersNum <= 500;

  const solve = useMutation({
    mutationFn: () =>
      api.cournotEquilibrium({
        a: aNum,
        b: bNum,
        c: cNum,
        n_players: playersNum,
        max_players: maxPlayersNum,
      }),
    onSuccess: (data) => setResult(data),
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Cournot solve failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const points = (result?.points ?? []).map((point) => ({
    N: point.n_players,
    q: point.q_per_firm,
    price: point.price,
    profit: point.profit_per_firm,
  }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>Cournot N-player equilibrium</CardTitle>
        <p className="mt-1 max-w-xl text-[12px] text-neutral-500 dark:text-neutral-400">
          Solve inverse-demand p(Q)=max(0,a−bQ) with constant marginal cost c through the ai-gateway.
        </p>
      </CardHeader>
      <CardContent>
        <div className="mb-5 grid grid-cols-2 gap-3 lg:grid-cols-[repeat(5,minmax(0,140px))_auto]">
          <NumberField id="games-cournot-a" label="a" value={a} onChange={setA} invalid={!Number.isFinite(aNum) || aNum <= 0} />
          <NumberField id="games-cournot-b" label="b" value={b} onChange={setB} invalid={!Number.isFinite(bNum) || bNum <= 0} />
          <NumberField id="games-cournot-c" label="c" value={c} onChange={setC} invalid={!Number.isFinite(cNum) || cNum < 0} />
          <NumberField
            id="games-cournot-n"
            label="N"
            value={players}
            onChange={setPlayers}
            invalid={!Number.isFinite(playersNum) || playersNum < 2 || playersNum > 500}
          />
          <NumberField
            id="games-cournot-max-n"
            label="Max N"
            value={maxPlayers}
            onChange={setMaxPlayers}
            invalid={!Number.isFinite(maxPlayersNum) || maxPlayersNum < playersNum || maxPlayersNum > 500}
          />
          <div className="col-span-2 flex items-end lg:col-span-1">
            <Button
              className="w-full"
              data-testid="games-cournot-solve"
              disabled={!valid || solve.isPending}
              onClick={() => solve.mutate()}
            >
              {solve.isPending ? 'Solving…' : 'Solve'}
            </Button>
          </div>
        </div>
        {result ? (
          <>
            <div className="mb-4 grid grid-cols-2 gap-3 lg:grid-cols-4">
              <CournotMetric label="q per firm" value={formatNumber(result.q_per_firm)} testId="games-cournot-q" />
              <CournotMetric label="Total Q" value={formatNumber(result.total_q)} />
              <CournotMetric label="Price" value={formatNumber(result.price)} />
              <CournotMetric label="Profit / firm" value={formatNumber(result.profit_per_firm)} />
            </div>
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
                    formatter={(v: unknown, name) => [
                      Number(v ?? 0).toFixed(2),
                      String(name),
                    ]}
                    labelFormatter={(v) => `N = ${v}`}
                  />
                  <Line
                    dataKey="q"
                    stroke="currentColor"
                    strokeWidth={1.5}
                    dot={{ r: 2, fill: 'currentColor' }}
                    isAnimationActive={false}
                  />
                  <Line
                    dataKey="profit"
                    stroke="#22c55e"
                    strokeWidth={1.2}
                    dot={false}
                    isAnimationActive={false}
                  />
                </LineChart>
              )}
            </ChartFrame>
            <div className="mt-4 flex flex-wrap items-center gap-3">
              {points.slice(0, 1).concat(points.slice(-2)).map((point) => (
                <Badge key={point.N} variant="outline" monospace>
                  q*{point.N} = {point.q.toFixed(2)}
                </Badge>
              ))}
            </div>
          </>
        ) : (
          <Empty title="No equilibrium" description="Solve the current Cournot setup to populate the curve." size="sm" />
        )}
      </CardContent>
    </Card>
  );
}

function NumberField({
  id,
  label,
  value,
  invalid,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  invalid: boolean;
  onChange: (value: string) => void;
}): React.ReactElement {
  return (
    <div className="space-y-1">
      <Label htmlFor={id}>{label}</Label>
      <Input
        id={id}
        data-testid={id}
        type="number"
        monospace
        value={value}
        invalid={value.length > 0 && invalid}
        onChange={(e) => onChange(e.target.value)}
      />
    </div>
  );
}

function CournotMetric({
  label,
  value,
  testId,
}: {
  label: string;
  value: React.ReactNode;
  testId?: string;
}): React.ReactElement {
  return (
    <div className="rounded-md border border-neutral-200 px-3 py-3 dark:border-neutral-800">
      <p className="text-[10px] font-medium uppercase tracking-[0.08em] text-neutral-500 dark:text-neutral-400">
        {label}
      </p>
      <p className="display mt-1 text-[20px] font-semibold tabular tracking-tight" data-testid={testId}>
        {value}
      </p>
    </div>
  );
}
