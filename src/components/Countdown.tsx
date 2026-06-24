/**
 * Countdown display. Pure: renders the engine-authoritative `seconds` value,
 * which the engine pushes once per second via `engine://tick`. Keeping it pure
 * satisfies the React purity rules and avoids client-side drift.
 */
import { formatCountdown } from "../lib/format";

export function Countdown({
  seconds,
  className,
  size = "text-6xl",
}: {
  seconds: number | bigint;
  className?: string;
  size?: string;
}) {
  return <span className={`tabular ${size} ${className ?? ""}`}>{formatCountdown(seconds)}</span>;
}
