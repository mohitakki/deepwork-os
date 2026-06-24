import { useEffect, useState } from "react";
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

import { Card, EmptyState } from "../components/primitives";
import * as api from "../ipc/commands";
import { num } from "../lib/format";

interface Point {
  date: string;
  score: number;
  hours: number;
}

function daysAgo(n: number): string {
  const d = new Date();
  d.setDate(d.getDate() - n);
  const p = (x: number) => x.toString().padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

const axis = { stroke: "var(--color-faint)", fontSize: 11 };

export function Analytics() {
  const [data, setData] = useState<Point[]>([]);

  useEffect(() => {
    api
      .scoreHistory(daysAgo(29), daysAgo(0))
      .then((rows) =>
        setData(
          rows.map((r) => ({
            date: r.local_date.slice(5),
            score: r.score,
            hours: +(num(r.deep_work_actual_sec) / 3600).toFixed(2),
          })),
        ),
      )
      .catch(() => {});
  }, []);

  if (data.length === 0) {
    return (
      <div className="mx-auto max-w-4xl">
        <EmptyState
          title="No history yet"
          description="As you run your schedule, daily focus scores and deep-work hours will chart here."
        />
      </div>
    );
  }

  return (
    <div className="mx-auto flex max-w-5xl flex-col gap-6">
      <Card>
        <h3 className="mb-4 text-base font-medium">Focus score over time</h3>
        <ResponsiveContainer width="100%" height={260}>
          <AreaChart data={data} margin={{ left: -16, right: 8, top: 8 }}>
            <defs>
              <linearGradient id="scoreFill" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="var(--color-accent)" stopOpacity={0.4} />
                <stop offset="100%" stopColor="var(--color-accent)" stopOpacity={0} />
              </linearGradient>
            </defs>
            <CartesianGrid stroke="var(--color-border)" vertical={false} />
            <XAxis dataKey="date" {...axis} tickLine={false} />
            <YAxis domain={[0, 100]} {...axis} tickLine={false} />
            <Tooltip
              contentStyle={{
                background: "var(--color-elevated)",
                border: "1px solid var(--color-border)",
                borderRadius: 8,
                color: "var(--color-text)",
              }}
            />
            <Area
              type="monotone"
              dataKey="score"
              stroke="var(--color-accent)"
              strokeWidth={2}
              fill="url(#scoreFill)"
            />
          </AreaChart>
        </ResponsiveContainer>
      </Card>

      <Card>
        <h3 className="mb-4 text-base font-medium">Deep-work hours per day</h3>
        <ResponsiveContainer width="100%" height={260}>
          <BarChart data={data} margin={{ left: -16, right: 8, top: 8 }}>
            <CartesianGrid stroke="var(--color-border)" vertical={false} />
            <XAxis dataKey="date" {...axis} tickLine={false} />
            <YAxis {...axis} tickLine={false} />
            <Tooltip
              cursor={{ fill: "var(--color-accent-soft)" }}
              contentStyle={{
                background: "var(--color-elevated)",
                border: "1px solid var(--color-border)",
                borderRadius: 8,
                color: "var(--color-text)",
              }}
            />
            <Bar dataKey="hours" fill="var(--color-teal)" radius={[4, 4, 0, 0]} />
          </BarChart>
        </ResponsiveContainer>
      </Card>
    </div>
  );
}
