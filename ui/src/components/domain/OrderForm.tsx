import * as React from 'react';
import { useMutation } from '@tanstack/react-query';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { useToast } from '@/components/ui/toast';
import { api, ApiError } from '@/lib/api';
import type {
  OrderType,
  PlaceOrderRequest,
  PlaceOrderResponse,
  Side,
  TimeInForce,
} from '@/lib/types';
import { cn } from '@/lib/cn';

const TYPES: OrderType[] = ['limit', 'market', 'ioc', 'fok', 'post-only'];
const TIFS: TimeInForce[] = ['gtc', 'ioc', 'fok', 'day'];

interface OrderFormProps {
  symbol: string;
  onSubmitted?: (response: PlaceOrderResponse, request: PlaceOrderRequest) => void;
}

export function OrderForm({ symbol, onSubmitted }: OrderFormProps): React.ReactElement {
  const { publish } = useToast();
  const [side, setSide] = React.useState<Side>('buy');
  const [type, setType] = React.useState<OrderType>('limit');
  const [tif, setTif] = React.useState<TimeInForce>('gtc');
  const [price, setPrice] = React.useState<string>('');
  const [qty, setQty] = React.useState<string>('');
  const [clientId, setClientId] = React.useState<string>('');

  const isPriceless = type === 'market';

  const priceNum = parseFloat(price);
  const qtyNum = parseFloat(qty);
  const clientIdValue = clientId.trim();

  const priceInvalid = !isPriceless && (Number.isNaN(priceNum) || priceNum <= 0);
  const qtyInvalid = Number.isNaN(qtyNum) || qtyNum <= 0;
  const clientIdInvalid = clientIdValue.length > 32;
  const disabled = qtyInvalid || (!isPriceless && priceInvalid) || clientIdInvalid;

  const mutation = useMutation({
    mutationFn: (body: PlaceOrderRequest) => api.placeOrder(body),
    onSuccess: (data, vars) => {
      const rejected = data.status.toLowerCase() === 'rejected';
      publish({
        variant: rejected ? 'danger' : 'success',
        title: rejected ? 'Order rejected' : 'Order accepted',
        description: `${data.order_id.slice(0, 12)} · status ${data.status}`,
      });
      onSubmitted?.(data, vars);
    },
    onError: (err) => {
      const message = err instanceof ApiError ? err.message : 'Unknown error';
      publish({ variant: 'danger', title: 'Order failed', description: message });
    },
  });

  const handleSubmit = React.useCallback(
    (e: React.FormEvent) => {
      e.preventDefault();
      if (disabled) return;
      const req: PlaceOrderRequest = {
        symbol,
        side,
        type,
        tif,
        qty: qtyNum,
        ...(isPriceless ? {} : { price: priceNum }),
        ...(clientIdValue ? { client_order_id: clientIdValue } : {}),
      };
      mutation.mutate(req);
    },
    [disabled, symbol, side, type, tif, qtyNum, isPriceless, priceNum, clientIdValue, mutation],
  );

  return (
    <form data-testid="order-form" onSubmit={handleSubmit} className="flex flex-col gap-4">
      {/* Side toggle */}
      <div className="grid grid-cols-2 gap-2">
        <SideToggle
          active={side === 'buy'}
          onClick={() => setSide('buy')}
          intent="buy"
          testId="order-side-buy"
        >
          Buy
        </SideToggle>
        <SideToggle
          active={side === 'sell'}
          onClick={() => setSide('sell')}
          intent="sell"
          testId="order-side-sell"
        >
          Sell
        </SideToggle>
      </div>

      <div className="grid grid-cols-2 gap-3">
        <div className="space-y-1">
          <Label htmlFor="order-type">Type</Label>
          <Select value={type} onValueChange={(v) => setType(v as OrderType)}>
            <SelectTrigger id="order-type" data-testid="order-type">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {TYPES.map((t) => (
                <SelectItem key={t} value={t} data-testid={`order-type-${t}`}>
                  {t.toUpperCase()}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="space-y-1">
          <Label htmlFor="order-tif">Time in force</Label>
          <Select value={tif} onValueChange={(v) => setTif(v as TimeInForce)}>
            <SelectTrigger id="order-tif" data-testid="order-tif">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {TIFS.map((t) => (
                <SelectItem key={t} value={t} data-testid={`order-tif-${t}`}>
                  {t.toUpperCase()}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      </div>

      <div className="space-y-1">
        <Label htmlFor="order-price">Price</Label>
        <Input
          id="order-price"
          data-testid="order-price"
          type="number"
          step="0.01"
          monospace
          value={isPriceless ? '' : price}
          disabled={isPriceless}
          placeholder={isPriceless ? 'Market price' : '0.00'}
          onChange={(e) => setPrice(e.target.value)}
          invalid={!isPriceless && price.length > 0 && priceInvalid}
        />
      </div>

      <div className="space-y-1">
        <Label htmlFor="order-qty">Quantity</Label>
        <Input
          id="order-qty"
          data-testid="order-qty"
          type="number"
          step="0.0001"
          monospace
          value={qty}
          placeholder="0.0000"
          onChange={(e) => setQty(e.target.value)}
          invalid={qty.length > 0 && qtyInvalid}
        />
      </div>

      <div className="space-y-1">
        <Label htmlFor="order-cid">Client order id (optional)</Label>
        <Input
          id="order-cid"
          data-testid="order-cid"
          monospace
          maxLength={32}
          value={clientId}
          onChange={(e) => setClientId(e.target.value)}
          placeholder="cid-..."
          invalid={clientId.length > 0 && clientIdInvalid}
        />
      </div>

      <Button
        type="submit"
        data-testid="order-submit"
        disabled={disabled || mutation.isPending}
        className={cn(
          side === 'buy'
            ? 'bg-green-600 text-white hover:bg-green-700 dark:bg-green-600 dark:hover:bg-green-500 dark:text-white'
            : 'bg-red-600 text-white hover:bg-red-700 dark:bg-red-600 dark:hover:bg-red-500 dark:text-white',
        )}
      >
        {mutation.isPending
          ? 'Submitting…'
          : `${side === 'buy' ? 'Buy' : 'Sell'} ${symbol}`}
      </Button>
    </form>
  );
}

function SideToggle({
  active,
  intent,
  onClick,
  testId,
  children,
}: {
  active: boolean;
  intent: 'buy' | 'sell';
  onClick: () => void;
  testId?: string;
  children: React.ReactNode;
}): React.ReactElement {
  const colorActive =
    intent === 'buy'
      ? 'border-green-500/40 bg-green-50 text-green-700 dark:bg-green-950/40 dark:text-green-400'
      : 'border-red-500/40 bg-red-50 text-red-700 dark:bg-red-950/40 dark:text-red-400';
  return (
    <button
      type="button"
      onClick={onClick}
      data-testid={testId}
      aria-pressed={active}
      className={cn(
        'inline-flex h-9 items-center justify-center rounded-md border text-[13px] font-medium uppercase tracking-[0.05em] transition-colors duration-150',
        active
          ? colorActive
          : 'border-neutral-200 bg-white text-neutral-600 hover:bg-neutral-50 dark:border-neutral-800 dark:bg-neutral-950 dark:text-neutral-400 dark:hover:bg-neutral-900',
      )}
    >
      {children}
    </button>
  );
}
