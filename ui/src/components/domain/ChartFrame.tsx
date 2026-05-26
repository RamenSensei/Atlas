import * as React from 'react';
import { cn } from '@/lib/cn';

interface ChartFrameProps {
  height: number;
  className?: string;
  children: (size: { width: number; height: number }) => React.ReactNode;
}

export function ChartFrame({
  height,
  className,
  children,
}: ChartFrameProps): React.ReactElement {
  const ref = React.useRef<HTMLDivElement | null>(null);
  const [width, setWidth] = React.useState(0);

  React.useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;

    const update = () => {
      const rect = el.getBoundingClientRect();
      setWidth(Math.max(0, Math.floor(rect.width)));
    };
    update();

    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  return (
    <div
      ref={ref}
      className={cn('w-full overflow-hidden', className)}
      style={{ height }}
      aria-hidden
    >
      {width > 0 && height > 0 ? children({ width, height }) : null}
    </div>
  );
}
