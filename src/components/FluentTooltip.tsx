import { ReactNode, useEffect, useId, useRef, useState } from 'react';

interface FluentTooltipProps {
  text: string;
  side?: 'top' | 'bottom' | 'left' | 'right';
  disabled?: boolean;
  delayMs?: number;
  className?: string;
  children: ReactNode;
}

/** Tooltip accesible estilo Windows 11 Fluent (hover y foco de teclado). */
export function FluentTooltip({
  text,
  side = 'top',
  disabled = false,
  delayMs = 260,
  className = '',
  children,
}: FluentTooltipProps) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const timerRef = useRef<number | null>(null);

  const clearTimer = () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  };

  useEffect(() => () => clearTimer(), []);

  if (disabled || !text.trim()) {
    return <>{children}</>;
  }

  const show = () => {
    clearTimer();
    timerRef.current = window.setTimeout(() => setOpen(true), delayMs);
  };

  const hide = () => {
    clearTimer();
    setOpen(false);
  };

  const positionClass =
    side === 'bottom'
      ? 'top-full left-1/2 -translate-x-1/2 mt-2'
      : side === 'right'
        ? 'left-full top-1/2 -translate-y-1/2 ml-2'
        : side === 'left'
          ? 'right-full top-1/2 -translate-y-1/2 mr-2'
          : 'bottom-full left-1/2 -translate-x-1/2 mb-2';

  return (
    <span
      className={`relative inline-flex ${className}`}
      onMouseEnter={show}
      onMouseLeave={hide}
      onFocus={show}
      onBlur={hide}
      aria-describedby={open ? id : undefined}
    >
      {children}
      {open && (
        <span
          id={id}
          role="tooltip"
          className={`fluent-overlay pointer-events-none absolute z-50 w-max max-w-[240px] px-2.5 py-1.5 rounded-[6px] text-[11px] leading-snug font-normal shadow-lg text-[var(--np-text)] animate-np-in ${positionClass}`}
        >
          {text}
        </span>
      )}
    </span>
  );
}
