import type { CalendarEntry } from "@patina/bindings/CalendarEntry";
import { Badge, EmptyState, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { CalendarDays, Gift, Rocket } from "lucide-react";
import { useMemo, useState } from "react";
import { Link } from "react-router";
import { itemHref } from "../../components/DiscoverCard";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { formatDate, formatMonth } from "../../lib/format";
import { api, fileUrl } from "../../lib/ipc";
import { keys } from "../../lib/queries";

const SKELETON_COUNT = 5;

/** Entries of store games grouped by calendar month, in order; the library has its own place. */
function byMonth(entries: CalendarEntry[], locale: string): [string, CalendarEntry[]][] {
  const groups = new Map<string, CalendarEntry[]>();
  for (const entry of entries) {
    if (entry.item.game_id !== null) continue;
    const month = formatMonth(locale, entry.date);
    groups.set(month, [...(groups.get(month) ?? []), entry]);
  }
  return [...groups.entries()];
}

export function Calendar() {
  const { locale, t } = useI18n();
  const calendar = useQuery({ queryKey: keys.calendar, queryFn: api.getCalendar });
  const months = useMemo(() => byMonth(calendar.data ?? [], locale), [calendar.data, locale]);

  if (calendar.isPending) {
    return (
      <div className="grid gap-2 xl:grid-cols-2" aria-busy="true">
        <Skeleton className="mb-1 h-7 w-40 xl:col-span-2" />
        {Array.from({ length: SKELETON_COUNT }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <Skeleton key={index} className="h-17.5 w-full" />
        ))}
      </div>
    );
  }
  if (calendar.isLoadingError) {
    return <QueryError error={calendar.error} onRetry={() => void calendar.refetch()} />;
  }
  if (months.length === 0) {
    return (
      <EmptyState
        className="mt-16"
        icon={CalendarDays}
        title={t("calendar-empty-title")}
        description={t("calendar-empty-description")}
      />
    );
  }
  return (
    <div className="list-in flex animate-none flex-col gap-8">
      {months.map(([month, entries]) => (
        <section key={month} aria-label={month}>
          <h2 className="mb-3 font-semibold text-fg text-lg">{month}</h2>
          <ul className="grid gap-2 xl:grid-cols-2">
            {entries.map((entry) => (
              <li key={`${entry.kind}-${entry.item.key}`}>
                <CalendarRow entry={entry} />
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}

function CalendarRow({ entry }: { entry: CalendarEntry }) {
  const { locale, t } = useI18n();
  const [hasFailed, setHasFailed] = useState(false);
  const image = hasFailed ? null : fileUrl(entry.item.header_path ?? entry.item.cover_path);
  const href = itemHref(entry.item);
  const content = (
    <>
      <div className="aspect-[460/215] w-28 shrink-0 overflow-hidden rounded-sm bg-surface-raised">
        {image && (
          <img
            src={image}
            alt=""
            loading="lazy"
            onError={() => setHasFailed(true)}
            className="h-full w-full object-cover"
          />
        )}
      </div>
      <div className="min-w-0 flex-1">
        <p className="truncate text-fg">{entry.item.title}</p>
        <p className="text-fg-subtle text-xs tabular-nums">{formatDate(locale, entry.date)}</p>
      </div>
      {entry.kind === "free_until" ? (
        <Badge tone="success" icon={Gift}>
          {t("calendar-free-until")}
        </Badge>
      ) : (
        <Badge tone="accent" icon={Rocket}>
          {entry.item.is_wishlisted ? t("calendar-wishlisted-release") : t("calendar-release")}
        </Badge>
      )}
    </>
  );
  const classes =
    "flex items-center gap-4 rounded-md border border-border bg-surface/85 p-2 pr-4 outline-none transition-colors duration-(--duration-fast) ease-standard hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus";
  if (href) {
    return (
      <Link to={href} className={classes}>
        {content}
      </Link>
    );
  }
  const storeUrl = entry.item.store_url;
  return storeUrl ? (
    <a
      href={storeUrl}
      className={classes}
      onClick={(event) => {
        event.preventDefault();
        void api.openLink(storeUrl);
      }}
    >
      {content}
    </a>
  ) : (
    <div className={classes}>{content}</div>
  );
}
