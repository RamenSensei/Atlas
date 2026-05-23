import * as React from 'react';
import { ArrowUpRight } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { PageHeader } from '@/components/domain/PageHeader';
import { ArchDiagram } from '@/components/domain/ArchDiagram';
import { useDocumentTitle } from '@/lib/hooks/useDocumentTitle';

export function AboutPage(): React.ReactElement {
  useDocumentTitle('About');

  return (
    <div className="px-6 py-8 sm:px-8">
      <PageHeader title="About" subtitle="What this dashboard is part of, at a glance." />

      {/* Hero */}
      <section className="mb-10 grid grid-cols-1 gap-8 lg:grid-cols-[1fr_auto] lg:items-end">
        <div>
          <p className="text-[11px] font-medium uppercase tracking-[0.16em] text-neutral-500 dark:text-neutral-400">
            Atlas-MARS
          </p>
          <h2 className="display mt-2 text-4xl font-semibold tracking-tightest sm:text-[64px] sm:leading-[1.05]">
            Market Architecture for Research & Simulation.
          </h2>
          <p className="mt-5 max-w-2xl text-[15px] leading-relaxed text-neutral-600 dark:text-neutral-300">
            A polyglot, AI-native trading platform that spans a low-latency Rust matching core, a
            Go control plane, and a Python research layer covering reinforcement learning,
            multi-agent game theory, LLM-assisted analysis, and on-chain DeFi/MEV simulation.
          </p>
          <div className="mt-5 flex items-center gap-3">
            <ExternalCallout href="#" label="GitHub" />
            <ExternalCallout href="/docs/architecture.md" label="Architecture" />
            <ExternalCallout href="/docs/api-contract.md" label="API contract" />
          </div>
        </div>
        <BadgesBlock />
      </section>

      {/* Architecture diagram */}
      <Card className="mb-6">
        <CardHeader>
          <CardTitle>System diagram</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="-mx-2 sm:mx-0">
            <ArchDiagram />
          </div>
        </CardContent>
      </Card>

      {/* Stack table */}
      <Card className="mb-6">
        <CardHeader>
          <CardTitle>Stack</CardTitle>
        </CardHeader>
        <CardContent className="p-0">
          <table className="w-full text-[13px]">
            <thead>
              <tr className="border-b border-neutral-200 bg-neutral-50/60 text-[10px] uppercase tracking-[0.08em] text-neutral-500 dark:border-neutral-800 dark:bg-neutral-900/30 dark:text-neutral-400">
                <th className="px-4 py-2.5 text-left font-medium">Layer</th>
                <th className="px-4 py-2.5 text-left font-medium">Language</th>
                <th className="px-4 py-2.5 text-left font-medium">Notes</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-neutral-100 dark:divide-neutral-900">
              <StackRow layer="UI" lang="TypeScript + React" notes="Vite · Tailwind · Radix · TanStack Query · Recharts" />
              <StackRow layer="Control plane" lang="Go" notes="HTTP/gRPC · REST · audit log · LLM proxy" />
              <StackRow layer="Order gateway" lang="Rust" notes="gRPC server · matching · risk · replay" />
              <StackRow layer="AI gateway" lang="Python" notes="FastAPI · AMM · web3 · games · LLM committee" />
              <StackRow layer="Storage" lang="Postgres + ClickHouse" notes="audit log · time-series" />
            </tbody>
          </table>
        </CardContent>
      </Card>

      {/* References */}
      <Card>
        <CardHeader>
          <CardTitle>Selected references</CardTitle>
        </CardHeader>
        <CardContent>
          <ul className="grid grid-cols-1 gap-x-6 gap-y-1.5 text-[13px] text-neutral-700 dark:text-neutral-300 sm:grid-cols-2">
            <Ref author="Avellaneda & Stoikov, 2008" title="High-frequency trading in a limit order book." />
            <Ref author="Hart & Mas-Colell, 2000" title="Adaptive procedure leading to correlated equilibrium." />
            <Ref author="Zinkevich et al., 2007" title="Counterfactual regret minimization." />
            <Ref author="Lanctot et al., 2017" title="PSRO: a unified game-theoretic approach." />
            <Ref author="Brown et al., 2019" title="Deep counterfactual regret minimization." />
            <Ref author="Buehler et al., 2018 / 2024" title="Deep Hedging." />
            <Ref author="Lipman et al., 2023" title="Flow Matching for generative modeling." />
            <Ref author="Chi et al., 2023" title="Diffusion Policy." />
            <Ref author="Gu & Dao, 2024" title="Mamba: linear-time sequence modeling." />
            <Ref author="Hansen et al., 2024" title="TD-MPC2." />
            <Ref author="DeepSeek-AI, 2025" title="DeepSeek-R1 / GRPO." />
            <Ref author="Adams et al., 2020 / 2021" title="Uniswap V2 / V3." />
            <Ref author="Daian et al., 2019" title="Flash Boys 2.0 (MEV)." />
            <Ref author="Gnosis, 2023+" title="CoW Swap batch auctions." />
          </ul>
          <p className="mt-6 text-[11px] text-neutral-500 dark:text-neutral-400">
            Licensed under MIT OR Apache-2.0 at your option.
          </p>
        </CardContent>
      </Card>
    </div>
  );
}

function ExternalCallout({
  href,
  label,
}: {
  href: string;
  label: string;
}): React.ReactElement {
  return (
    <a
      href={href}
      target={href.startsWith('http') ? '_blank' : undefined}
      rel="noopener noreferrer"
      className="inline-flex items-center gap-1.5 rounded-md border border-neutral-200 bg-white px-3 py-1.5 text-[12px] font-medium text-neutral-700 transition-colors duration-150 hover:bg-neutral-50 dark:border-neutral-800 dark:bg-neutral-950 dark:text-neutral-300 dark:hover:bg-neutral-900"
    >
      {label}
      <ArrowUpRight className="h-3 w-3" />
    </a>
  );
}

function BadgesBlock(): React.ReactElement {
  return (
    <ul className="flex flex-wrap gap-2 text-[11px] font-mono">
      <li className="rounded border border-neutral-200 px-2 py-1 dark:border-neutral-800">rust 1.79+</li>
      <li className="rounded border border-neutral-200 px-2 py-1 dark:border-neutral-800">go 1.22+</li>
      <li className="rounded border border-neutral-200 px-2 py-1 dark:border-neutral-800">python 3.11+</li>
      <li className="rounded border border-neutral-200 px-2 py-1 dark:border-neutral-800">345 tests</li>
    </ul>
  );
}

function StackRow({
  layer,
  lang,
  notes,
}: {
  layer: string;
  lang: string;
  notes: string;
}): React.ReactElement {
  return (
    <tr className="hover:bg-neutral-50/60 dark:hover:bg-neutral-900/30">
      <td className="px-4 py-2 font-medium text-neutral-900 dark:text-neutral-100">{layer}</td>
      <td className="px-4 py-2 font-mono text-[12px] text-neutral-700 dark:text-neutral-300">{lang}</td>
      <td className="px-4 py-2 text-neutral-500 dark:text-neutral-400">{notes}</td>
    </tr>
  );
}

function Ref({ author, title }: { author: string; title: string }): React.ReactElement {
  return (
    <li className="border-b border-neutral-100 py-1 last:border-0 dark:border-neutral-900">
      <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">{author}</span>
      <span className="ml-2">{title}</span>
    </li>
  );
}
