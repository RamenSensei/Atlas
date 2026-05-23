import * as React from 'react';
import { cn } from '@/lib/cn';

/**
 * Architecture diagram for /about — a tasteful black-and-white SVG.
 * No fills, mono labels.
 */
export function ArchDiagram({ className }: { className?: string }): React.ReactElement {
  return (
    <svg
      role="img"
      aria-labelledby="arch-title"
      viewBox="0 0 760 360"
      className={cn(
        'w-full max-w-4xl text-neutral-700 dark:text-neutral-300',
        className,
      )}
      fill="none"
    >
      <title id="arch-title">Atlas-MARS service architecture</title>

      <defs>
        <marker
          id="arrow"
          viewBox="0 0 10 10"
          refX="9"
          refY="5"
          markerWidth="6"
          markerHeight="6"
          orient="auto-start-reverse"
        >
          <path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor" />
        </marker>
      </defs>

      {/* UI box */}
      <Box x={20} y={20} w={170} h={64} label="ui (React)" sub="Vite · TS · Tailwind" />

      {/* control-plane */}
      <Box x={295} y={20} w={170} h={64} label="control-plane" sub="Go · REST · gRPC" />

      {/* order-gateway */}
      <Box x={570} y={20} w={170} h={64} label="order-gateway" sub="Rust · gRPC" emphasized />

      {/* matching/risk */}
      <Box x={570} y={140} w={170} h={64} label="matching-engine" sub="Rust" />
      <Box x={570} y={228} w={170} h={64} label="risk-engine" sub="Rust" />

      {/* AI gateway */}
      <Box x={295} y={140} w={170} h={64} label="ai-gateway" sub="Python · FastAPI" />

      {/* LLM gateway */}
      <Box x={295} y={228} w={170} h={64} label="llm-gateway" sub="Go · approvals" />

      {/* Postgres / ClickHouse */}
      <Box x={570} y={316} w={75} h={32} label="Postgres" small />
      <Box x={665} y={316} w={75} h={32} label="ClickHouse" small />

      {/* connections */}
      {/* UI -> control-plane */}
      <Edge from={{ x: 190, y: 52 }} to={{ x: 295, y: 52 }} label="REST" />
      {/* control-plane -> order-gateway */}
      <Edge from={{ x: 465, y: 52 }} to={{ x: 570, y: 52 }} label="gRPC" />
      {/* control-plane -> ai-gateway */}
      <Edge from={{ x: 380, y: 84 }} to={{ x: 380, y: 140 }} label="HTTP" vertical />
      {/* control-plane -> llm-gateway */}
      <Edge
        from={{ x: 380, y: 196 }}
        to={{ x: 380, y: 228 }}
        label=""
        vertical
      />
      {/* order-gateway -> matching */}
      <Edge from={{ x: 655, y: 84 }} to={{ x: 655, y: 140 }} vertical />
      {/* matching -> risk */}
      <Edge from={{ x: 655, y: 204 }} to={{ x: 655, y: 228 }} vertical />
      {/* risk -> dbs */}
      <Edge from={{ x: 608, y: 292 }} to={{ x: 608, y: 316 }} vertical />
      <Edge from={{ x: 702, y: 292 }} to={{ x: 702, y: 316 }} vertical />
    </svg>
  );
}

function Box({
  x,
  y,
  w,
  h,
  label,
  sub,
  emphasized,
  small,
}: {
  x: number;
  y: number;
  w: number;
  h: number;
  label: string;
  sub?: string;
  emphasized?: boolean;
  small?: boolean;
}): React.ReactElement {
  const strokeWidth = emphasized ? 1.5 : 1;
  return (
    <g>
      <rect
        x={x}
        y={y}
        width={w}
        height={h}
        rx="6"
        ry="6"
        stroke="currentColor"
        strokeWidth={strokeWidth}
        fill="transparent"
      />
      <text
        x={x + 12}
        y={y + (small ? 21 : 26)}
        fontFamily="JetBrains Mono, ui-monospace, monospace"
        fontSize={small ? 11 : 13}
        fontWeight={600}
        fill="currentColor"
      >
        {label}
      </text>
      {sub ? (
        <text
          x={x + 12}
          y={y + 46}
          fontFamily="Inter, system-ui, sans-serif"
          fontSize={11}
          fill="currentColor"
          opacity={0.55}
        >
          {sub}
        </text>
      ) : null}
    </g>
  );
}

function Edge({
  from,
  to,
  label,
  vertical,
}: {
  from: { x: number; y: number };
  to: { x: number; y: number };
  label?: string;
  vertical?: boolean;
}): React.ReactElement {
  // Position label at midpoint, offset for legibility.
  const mx = (from.x + to.x) / 2;
  const my = (from.y + to.y) / 2;
  return (
    <g>
      <line
        x1={from.x}
        y1={from.y}
        x2={to.x}
        y2={to.y}
        stroke="currentColor"
        strokeWidth={1}
        markerEnd="url(#arrow)"
      />
      {label ? (
        <text
          x={vertical ? mx + 6 : mx}
          y={vertical ? my : my - 5}
          fontFamily="JetBrains Mono, monospace"
          fontSize={10}
          textAnchor={vertical ? 'start' : 'middle'}
          fill="currentColor"
          opacity={0.5}
        >
          {label}
        </text>
      ) : null}
    </g>
  );
}
