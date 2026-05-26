import * as React from 'react';
import { useQuery } from '@tanstack/react-query';
import { Radio, Server, WifiOff } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Tooltip } from '@/components/ui/tooltip';
import { api } from '@/lib/api';
import { cn } from '@/lib/cn';

export function EnvironmentStatus(): React.ReactElement {
  const system = useQuery({
    queryKey: ['system-info-topbar'],
    queryFn: ({ signal }) => api.systemInfo({ signal }),
    refetchInterval: 10_000,
  });
  const metrics = useQuery({
    queryKey: ['metrics-summary-source'],
    queryFn: ({ signal }) => api.metricsSummary({ signal }),
    refetchInterval: 10_000,
  });

  const services = system.data?.services ?? [];
  const allHealthy = services.length > 0 && services.every((svc) => svc.healthy);
  const source = metrics.data?.source ?? 'unknown';
  const marketDataSource = metrics.data?.market_data_source ?? 'none';
  const marketDataVenue = metrics.data?.market_data_venue ?? 'unknown';
  const marketDataConnected = metrics.data?.market_data_connected ?? false;
  const offline = system.isError || services.length === 0;
  const variant = offline ? 'danger' : allHealthy ? 'success' : 'outline';
  const label = offline ? 'Offline' : allHealthy ? 'Local live' : 'Degraded';

  return (
    <Tooltip
      side="bottom"
      content={
        <div className="min-w-[230px] space-y-2">
          <div className="flex items-center justify-between gap-3">
            <span>Metrics</span>
            <span className="font-mono">{source}</span>
          </div>
          <div className="flex items-center justify-between gap-3">
            <span>Market data</span>
            <span
              className={cn(
                'flex max-w-[150px] items-center gap-1 truncate font-mono',
                marketDataConnected ? 'text-green-300 dark:text-green-700' : 'text-amber-300 dark:text-amber-700',
              )}
            >
              <Radio className="h-3 w-3 shrink-0" />
              {marketDataSource}/{marketDataVenue}
            </span>
          </div>
          <div className="space-y-1">
            {services.map((svc) => (
              <div key={svc.name} className="flex items-center justify-between gap-3">
                <span className="font-mono">{svc.name}</span>
                <span
                  className={cn(
                    'max-w-[150px] truncate font-mono',
                    svc.healthy ? 'text-green-300 dark:text-green-700' : 'text-red-300 dark:text-red-700',
                  )}
                >
                  {svc.address}
                </span>
              </div>
            ))}
          </div>
        </div>
      }
    >
      <Badge
        data-testid="environment-status"
        variant={variant}
        className="hidden h-7 rounded-md px-2 normal-case tracking-normal sm:inline-flex"
      >
        {offline ? <WifiOff className="h-3.5 w-3.5" /> : <Server className="h-3.5 w-3.5" />}
        <span className="font-mono text-[11px]">{label}</span>
      </Badge>
    </Tooltip>
  );
}
