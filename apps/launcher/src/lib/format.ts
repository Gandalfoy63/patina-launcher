import { dateTimeFormat, numberFormat } from "@patina/ui";

export { formatBytes, formatRelativeTime } from "@patina/ui";

const MINUTES_PER_HOUR = 60;

export function formatPlaytime(locale: string, minutes: number): string {
  if (minutes < MINUTES_PER_HOUR) {
    return numberFormat(locale, {
      style: "unit",
      unit: "minute",
      unitDisplay: "short",
    }).format(minutes);
  }
  const hours = Math.round((minutes / MINUTES_PER_HOUR) * 10) / 10;
  return numberFormat(locale, {
    style: "unit",
    unit: "hour",
    unitDisplay: "short",
    maximumFractionDigits: 1,
  }).format(hours);
}

/** "3 days ago", from Unix seconds. */

export function formatDate(locale: string, unixSeconds: number): string {
  return dateTimeFormat(locale, { dateStyle: "medium" }).format(unixSeconds * 1000);
}

const CENTS_PER_UNIT = 100;

/** A store price: "19,99 €" or "$19.99". */
export function formatPrice(locale: string, cents: number, currency: string): string {
  return numberFormat(locale, { style: "currency", currency }).format(cents / CENTS_PER_UNIT);
}

/** A price step of a filter: "$10", with cents only when it has some. */
export function formatWholePrice(locale: string, cents: number, currency: string): string {
  const options = { style: "currency", currency, trailingZeroDisplay: "stripIfInteger" } as const;
  return numberFormat(locale, options).format(cents / CENTS_PER_UNIT);
}

/** "March 2026", for the release calendar. */
export function formatMonth(locale: string, unixSeconds: number): string {
  return dateTimeFormat(locale, { month: "long", year: "numeric" }).format(unixSeconds * 1000);
}

/** Weekday, date and time, for scheduled events. */
export function formatDateTime(locale: string, unixSeconds: number): string {
  return dateTimeFormat(locale, {
    weekday: "long",
    day: "numeric",
    month: "long",
    hour: "numeric",
    minute: "2-digit",
  }).format(new Date(unixSeconds * 1000));
}
