import type { TimeSlot } from "../types/api";

/**
 * Formats an ISO-8601 UTC instant in the clinic's IANA timezone.
 */
export function formatInstantInClinicTimezone(
  isoInstant: string,
  clinicTimezone: string,
  locale = "en-US"
): string {
  const date = new Date(isoInstant);
  if (Number.isNaN(date.getTime())) {
    throw new Error(`Invalid ISO instant: ${isoInstant}`);
  }

  return new Intl.DateTimeFormat(locale, {
    timeZone: clinicTimezone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).format(date);
}

/**
 * Checks whether two half-open intervals [start, end) overlap.
 * Contiguous intervals (a.ends_at === b.starts_at) do NOT overlap.
 */
export function intervalsOverlap(a: TimeSlot, b: TimeSlot): boolean {
  const aStart = Date.parse(a.starts_at);
  const aEnd = Date.parse(a.ends_at);
  const bStart = Date.parse(b.starts_at);
  const bEnd = Date.parse(b.ends_at);

  return aStart < bEnd && aEnd > bStart;
}
