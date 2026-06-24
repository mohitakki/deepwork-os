/** Themed presentational primitives (PRD §9.4). All colors from tokens. */
import { motion, type HTMLMotionProps } from "motion/react";
import type { ReactNode } from "react";

import { duration, easing } from "../design/motion";
import { cx } from "../lib/cx";

type ButtonVariant = "primary" | "ghost" | "danger";

interface ButtonProps extends HTMLMotionProps<"button"> {
  variant?: ButtonVariant;
}

const buttonStyles: Record<ButtonVariant, string> = {
  primary:
    "text-[#04130f] font-semibold border border-[color:var(--color-accent-bright)]/40 [background-image:linear-gradient(to_bottom,var(--color-accent-bright),var(--color-accent))] shadow-[var(--shadow-accent)] hover:brightness-110 disabled:opacity-40 disabled:shadow-none",
  ghost:
    "bg-[color:var(--color-elevated)]/60 text-muted hover:bg-elevated hover:text-text border border-border",
  danger:
    "bg-transparent text-danger border border-[color:var(--color-danger)]/40 hover:bg-[color:var(--color-danger)]/10",
};

export function Button({ variant = "primary", className, children, ...rest }: ButtonProps) {
  return (
    <motion.button
      whileTap={{ scale: 0.97 }}
      transition={{ duration: duration.micro, ease: easing.out }}
      className={cx(
        "inline-flex items-center justify-center gap-2 rounded-[var(--radius-control)] px-4 h-9 text-sm font-medium tracking-tight transition-[filter,background-color,color] disabled:cursor-not-allowed",
        buttonStyles[variant],
        className as string | undefined,
      )}
      {...rest}
    >
      {children}
    </motion.button>
  );
}

export function Card({
  children,
  className,
  onClick,
}: {
  children: ReactNode;
  className?: string;
  onClick?: () => void;
}) {
  return (
    <div
      onClick={onClick}
      className={cx(
        "surface-card relative rounded-[var(--radius-card)] bg-surface border border-border p-5",
        onClick && "cursor-pointer transition-colors hover:border-border-strong",
        className,
      )}
    >
      {children}
    </div>
  );
}

export function Badge({
  children,
  color = "var(--color-accent)",
}: {
  children: ReactNode;
  color?: string;
}) {
  return (
    <span
      className="inline-flex items-center rounded-full px-2.5 py-0.5 text-xs font-medium"
      style={{
        backgroundColor: `color-mix(in srgb, ${color} 16%, transparent)`,
        color,
        boxShadow: `inset 0 0 0 1px color-mix(in srgb, ${color} 35%, transparent)`,
      }}
    >
      {children}
    </span>
  );
}

export function StatPill({
  label,
  value,
  accent = "var(--color-faint)",
}: {
  label: string;
  value: ReactNode;
  accent?: string;
}) {
  return (
    <div className="surface-card relative flex flex-col gap-1.5 overflow-hidden rounded-[var(--radius-card)] border border-border bg-surface px-4 py-3.5">
      {/* accent spine */}
      <span className="absolute inset-y-2 left-0 w-px rounded-full" style={{ backgroundColor: accent }} />
      <span className="text-[11px] uppercase tracking-[0.14em] text-faint">{label}</span>
      <span className="truncate text-xl text-text tabular">{value}</span>
    </div>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="inline-flex items-center gap-3"
    >
      <span
        className={cx(
          "relative h-6 w-10 rounded-full transition-colors",
          checked ? "bg-accent" : "bg-border-strong",
        )}
      >
        <motion.span
          layout
          transition={{ duration: duration.micro, ease: easing.out }}
          className="absolute top-0.5 h-5 w-5 rounded-full bg-white shadow-sm"
          style={{ left: checked ? 18 : 2 }}
        />
      </span>
      {label && <span className="text-sm text-muted">{label}</span>}
    </button>
  );
}

export function EmptyState({
  title,
  description,
  action,
}: {
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center justify-center gap-3 rounded-[var(--radius-card)] border border-dashed border-border py-16 text-center">
      <h3 className="font-sans text-base font-medium text-text">{title}</h3>
      <p className="max-w-sm text-sm text-muted">{description}</p>
      {action}
    </div>
  );
}
