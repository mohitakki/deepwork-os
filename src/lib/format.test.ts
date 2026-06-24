import { describe, expect, it } from "vitest";

import { formatCountdown, formatHoursMinutes, minuteToHHMM, num } from "./format";

describe("format helpers", () => {
  it("formats countdowns", () => {
    expect(formatCountdown(0)).toBe("0:00");
    expect(formatCountdown(65)).toBe("1:05");
    expect(formatCountdown(3661)).toBe("1:01:01");
    expect(formatCountdown(-5)).toBe("0:00");
  });

  it("coerces bigint", () => {
    expect(num(10n)).toBe(10);
    expect(num(10)).toBe(10);
  });

  it("formats minute-of-day", () => {
    expect(minuteToHHMM(0)).toBe("00:00");
    expect(minuteToHHMM(570)).toBe("09:30");
    expect(minuteToHHMM(1439)).toBe("23:59");
  });

  it("formats hours/minutes", () => {
    expect(formatHoursMinutes(3600)).toBe("1h 0m");
    expect(formatHoursMinutes(1800)).toBe("30m");
    expect(formatHoursMinutes(5400n)).toBe("1h 30m");
  });
});
