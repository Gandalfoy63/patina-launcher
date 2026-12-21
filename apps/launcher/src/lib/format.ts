const MINUTES_PER_HOUR = 60;
const BYTE_UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;
const BYTES_PER_UNIT = 1000;

export function formatPlaytime(locale: string, minutes: number): string {
  if (minutes < MINUTES_PER_HOUR) {
    return new Intl.NumberFormat(locale, {
      style: "unit",
      unit: "minute",
      unitDisplay: "short",
    }).format(minutes);
  }
  const hours = Math.round((minutes / MINUTES_PER_HOUR) * 10) / 10;
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "hour",
    unitDisplay: "short",
    maximumFractionDigits: 1,
  }).format(hours);
}

export function formatBytes(locale: string, bytes: number): string {
  let value = bytes;
  let unitIndex = 0;
  while (value >= BYTES_PER_UNIT && unitIndex < BYTE_UNITS.length - 1) {
    value /= BYTES_PER_UNIT;
    unitIndex += 1;
  }
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: BYTE_UNITS[unitIndex],
    unitDisplay: "short",
    maximumFractionDigits: value < 10 ? 1 : 0,
  }).format(value);
}

/** "3 days ago", from Unix seconds. */
export function formatRelativeTime(locale: string, unixSeconds: number): string {
  const seconds = unixSeconds - Date.now() / 1000;
  const steps: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31_536_000],
    ["month", 2_592_000],
    ["week", 604_800],
    ["day", 86_400],
    ["hour", 3_600],
    ["minute", 60],
  ];
  const formatter = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  for (const [unit, size] of steps) {
    if (Math.abs(seconds) >= size) return formatter.format(Math.round(seconds / size), unit);
  }
  return formatter.format(0, "minute");
}

export function formatDate(locale: string, unixSeconds: number): string {
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium" }).format(unixSeconds * 1000);
}

const CENTS_PER_UNIT = 100;

/** A store price: "19,99 €" or "$19.99". */
export function formatPrice(locale: string, cents: number, currency: string): string {
  return new Intl.NumberFormat(locale, { style: "currency", currency }).format(
    cents / CENTS_PER_UNIT,
  );
}

/** "March 2026", for the release calendar. */
export function formatMonth(locale: string, unixSeconds: number): string {
  return new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(
    unixSeconds * 1000,
  );
}

/** Weekday, date and time, for scheduled events. */
export function formatDateTime(locale: string, unixSeconds: number): string {
  return new Intl.DateTimeFormat(locale, {
    weekday: "long",
    day: "numeric",
    month: "long",
    hour: "numeric",
    minute: "2-digit",
  }).format(new Date(unixSeconds * 1000));
}
