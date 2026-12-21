import { describe, expect, it } from "vitest";
import { formatInstantInClinicTimezone, intervalsOverlap } from "./time";

describe("time helpers", () => {
  it("formats UTC instants in the clinic timezone across day boundaries", () => {
    // 2026-12-11T01:30:00Z is 2026-12-10 22:30 in America/Argentina/Buenos_Aires (UTC-3)
    const formatted = formatInstantInClinicTimezone(
      "2026-12-11T01:30:00Z",
      "America/Argentina/Buenos_Aires",
      "en-GB"
    );

    expect(formatted).toContain("10/12/2026");
    expect(formatted).toContain("22:30");
  });

  it("treats intervals as half-open [start, end) so touching boundaries do not overlap", () => {
    const first = {
      starts_at: "2026-12-10T12:00:00Z",
      ends_at: "2026-12-10T12:30:00Z"
    };
    const contiguous = {
      starts_at: "2026-12-10T12:30:00Z",
      ends_at: "2026-12-10T13:00:00Z"
    };
    const partialOverlap = {
      starts_at: "2026-12-10T12:15:00Z",
      ends_at: "2026-12-10T12:45:00Z"
    };

    expect(intervalsOverlap(first, contiguous)).toBe(false);
    expect(intervalsOverlap(first, partialOverlap)).toBe(true);
  });
});
