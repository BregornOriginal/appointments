import { describe, expect, test } from "vitest";
import type { ScheduleInterval } from "../api/client";
import {
  normalizeScheduleIntervals,
  normalizeScheduleForBackend,
  timeToMicros,
  validateScheduleIntervals,
} from "../operational/scheduleValidation";

const interval = (day_of_week: number, start_time: string, end_time: string): ScheduleInterval => ({
  day_of_week,
  start_time,
  end_time,
});

describe("weekly schedule temporal validation", () => {
  test("preserves Sunday numbering and sorts Monday through Sunday by backend values", () => {
    const result = normalizeScheduleIntervals([
      interval(0, "09:00:00", "10:00:00"),
      interval(1, "08:00:00", "09:00:00"),
    ]);
    expect(result?.map((item) => item.day_of_week)).toEqual([0, 1]);
  });
  test("round-trips whole seconds and six-digit microseconds", () => {
    expect(timeToMicros("00:00:00")).toBe(0);
    expect(timeToMicros("23:59:59.999999")).toBe(86_399_999_999);
    expect(
      validateScheduleIntervals([interval(1, "09:00:00.123456", "10:00:00.123456")]),
    ).toBeUndefined();
  });
  test("accepts minute-only input and normalizes only edited precision", () => {
    const minuteOnly = [interval(1, "09:15", "10:30")];
    expect(validateScheduleIntervals(minuteOnly)).toBeUndefined();
    expect(normalizeScheduleForBackend(minuteOnly)).toEqual([interval(1, "09:15:00", "10:30:00")]);
    const unchanged = [interval(1, "09:15:00.123456", "10:30:00.654321")];
    expect(normalizeScheduleForBackend(unchanged)).toEqual(unchanged);
  });
  test("accepts empty and adjacent intervals, rejects invalid temporal values", () => {
    expect(validateScheduleIntervals([])).toBeUndefined();
    expect(
      validateScheduleIntervals([
        interval(1, "09:00:00", "10:00:00"),
        interval(1, "10:00:00", "11:00:00"),
      ]),
    ).toBeUndefined();
    for (const value of [
      interval(7, "09:00:00", "10:00:00"),
      interval(1, "10:00:00", "09:00:00"),
      interval(1, "09:00:00", "09:00:00"),
      interval(1, "09:00:00", "10:00:00.1234567"),
      interval(1, "23:59:59", "24:00:00"),
      interval(1, "23:59:59", "23:59:60"),
    ])
      expect(validateScheduleIntervals([value])).toBeTruthy();
  });
  test("rejects duplicates and overlaps without imposing artificial granularity", () => {
    expect(
      validateScheduleIntervals([
        interval(1, "09:00:00.000001", "09:00:00.000002"),
        interval(1, "09:00:00.000001", "09:00:00.000003"),
      ]),
    ).toContain("superponerse");
    expect(validateScheduleIntervals([interval(1, "09:07:13", "09:08:17")])).toBeUndefined();
  });
});
