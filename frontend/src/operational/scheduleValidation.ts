import type { ScheduleInterval } from "../api/client";

export const WEEKDAYS = [
  { value: 1, label: "Lunes" },
  { value: 2, label: "Martes" },
  { value: 3, label: "Miércoles" },
  { value: 4, label: "Jueves" },
  { value: 5, label: "Viernes" },
  { value: 6, label: "Sábado" },
  { value: 0, label: "Domingo" },
] as const;

const TIME_PATTERN = /^(?:[01]\d|2[0-3]):[0-5]\d(?::[0-5]\d(?:\.\d{1,6})?)?$/;
const MICROS_PER_SECOND = 1_000_000;

export function timeToMicros(value: string): number | undefined {
  if (!TIME_PATTERN.test(value)) return undefined;
  const [clock, fraction = ""] = value.split(".");
  const [hours, minutes, seconds = 0] = clock.split(":").map(Number);
  return (
    ((hours * 60 + minutes) * 60 + seconds) * MICROS_PER_SECOND + Number(fraction.padEnd(6, "0"))
  );
}

export function validateScheduleIntervals(intervals: ScheduleInterval[]): string | undefined {
  const ordered = normalizeScheduleIntervals(intervals);
  if (!ordered) return "Elegí un día válido y horarios locales en formato HH:mm.";
  for (const interval of ordered) {
    const start = timeToMicros(interval.start_time);
    const end = timeToMicros(interval.end_time);
    if (start === undefined || end === undefined || start >= end)
      return "Cada intervalo debe tener un inicio válido anterior al fin.";
  }
  for (let index = 1; index < ordered.length; index += 1) {
    const previous = ordered[index - 1];
    const current = ordered[index];
    if (
      previous.day_of_week === current.day_of_week &&
      timeToMicros(current.start_time)! < timeToMicros(previous.end_time)!
    )
      return "Los intervalos pueden ser adyacentes, pero no superponerse ni duplicarse.";
  }
  return undefined;
}

export function displayTime(value: string): string {
  return value.slice(0, 5);
}

export function displayScheduleTime(value: string): string {
  const micros = timeToMicros(value);
  return micros !== undefined && micros % (60 * MICROS_PER_SECOND) !== 0
    ? `${displayTime(value)} (precisión ${value.slice(5)})`
    : displayTime(value);
}

export function normalizeScheduleForBackend(intervals: ScheduleInterval[]): ScheduleInterval[] {
  return intervals.map((interval) => ({
    ...interval,
    start_time:
      interval.start_time.length === 5 ? `${interval.start_time}:00` : interval.start_time,
    end_time: interval.end_time.length === 5 ? `${interval.end_time}:00` : interval.end_time,
  }));
}

export function normalizeScheduleIntervals(
  intervals: ScheduleInterval[],
): ScheduleInterval[] | undefined {
  if (
    intervals.some(
      (interval) =>
        !Number.isInteger(interval.day_of_week) ||
        interval.day_of_week < 0 ||
        interval.day_of_week > 6,
    )
  )
    return undefined;
  return [...intervals].sort(
    (left, right) =>
      left.day_of_week - right.day_of_week ||
      (timeToMicros(left.start_time) ?? -1) - (timeToMicros(right.start_time) ?? -1) ||
      (timeToMicros(left.end_time) ?? -1) - (timeToMicros(right.end_time) ?? -1),
  );
}

export function scheduleIntervalsEqual(
  left: ScheduleInterval[],
  right: ScheduleInterval[],
): boolean {
  return JSON.stringify(left) === JSON.stringify(right);
}
