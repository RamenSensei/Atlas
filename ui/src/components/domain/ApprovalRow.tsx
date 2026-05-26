import * as React from 'react';
import { useMutation } from '@tanstack/react-query';
import { CheckCircle2, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { useToast } from '@/components/ui/toast';
import { api, ApiError } from '@/lib/api';
import { formatRelativeTime, truncateId } from '@/lib/format';
import type { PendingApproval } from '@/lib/types';

interface ApprovalRowProps {
  item: PendingApproval;
  actor: string;
  onResolved?: (id: string) => void;
}

export function ApprovalRow({ item, actor, onResolved }: ApprovalRowProps): React.ReactElement {
  const { publish } = useToast();

  const decide = useMutation({
    mutationFn: ({ decision }: { decision: 'approve' | 'reject' }) =>
      api.decideApproval(item.id, { decision, actor }),
    onSuccess: (_data, vars) => {
      publish({
        variant: vars.decision === 'approve' ? 'success' : 'default',
        title: vars.decision === 'approve' ? 'Approved' : 'Rejected',
        description: `Approval ${truncateId(item.id)}`,
      });
      onResolved?.(item.id);
    },
    onError: (err) =>
      publish({
        variant: 'danger',
        title: 'Decision failed',
        description: err instanceof ApiError ? err.message : 'Unknown error',
      }),
  });

  const score = item.risk_score;

  return (
    <li className="flex flex-col gap-3 rounded-md border border-neutral-200 bg-white p-3 dark:border-neutral-800 dark:bg-neutral-950">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span className="font-mono text-[11px] text-neutral-500 dark:text-neutral-400">
            {truncateId(item.id, 6, 4)}
          </span>
          <Badge
            variant={score >= 0.7 ? 'danger' : score >= 0.4 ? 'warning' : 'info'}
          >
            risk {(score * 100).toFixed(0)}
          </Badge>
        </div>
        <span className="text-[11px] text-neutral-400 dark:text-neutral-500">
          {formatRelativeTime(item.requested_at)}
        </span>
      </div>
      <div>
        <p className="text-[12px] font-medium text-neutral-900 dark:text-neutral-100">
          {item.action}
        </p>
        <p className="text-[11px] text-neutral-500 dark:text-neutral-400">by {item.agent}</p>
      </div>
      <div className="flex items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          data-testid="approval-approve"
          disabled={decide.isPending}
          onClick={() => decide.mutate({ decision: 'approve' })}
          className="flex-1"
        >
          <CheckCircle2 className="h-3.5 w-3.5" /> Approve
        </Button>
        <Button
          variant="outline"
          size="sm"
          data-testid="approval-reject"
          disabled={decide.isPending}
          onClick={() => decide.mutate({ decision: 'reject' })}
          className="flex-1"
        >
          <X className="h-3.5 w-3.5" /> Reject
        </Button>
      </div>
    </li>
  );
}
