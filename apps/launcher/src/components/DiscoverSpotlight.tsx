import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { DiscoverRow } from "@patina/bindings/DiscoverRow";
import { Badge, buttonClasses, cx } from "@patina/ui";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowRight, Gift, Heart } from "lucide-react";
import { type ReactNode, useState } from "react";
import { Link } from "react-router";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { fileUrl } from "../lib/ipc";
import { itemCaption, itemHref, matchExplanation } from "./DiscoverCard";

/** Games beside the spotlight, like the Epic Games Store's front page. */
const SPOTLIGHT_SIZE = 6;
/** Entries in each ranked column, like Steam's and Epic's top lists. */
const COLUMN_SIZE = 5;
const COLUMN_KINDS = ["top_sellers", "new_releases", "on_sale"] as const;

/** Opens the game's page in Patina, or its store page when Patina has none. */
function ItemLink({
  item,
  className,
  children,
  onFocus,
}: {
  item: DiscoverItem;
  className?: string;
  children: ReactNode;
  onFocus?: () => void;
}) {
  const href = itemHref(item);
  if (href) {
    return (
      <Link to={href} className={className} onFocus={onFocus} onMouseEnter={onFocus}>
        {children}
      </Link>
    );
  }
  return (
    <a
      href={item.store_url ?? "#"}
      className={className}
      onFocus={onFocus}
      onMouseEnter={onFocus}
      onClick={(event) => {
        event.preventDefault();
        if (item.store_url) void openUrl(item.store_url);
      }}
    >
      {children}
    </a>
  );
}

function Wide({ item, className }: { item: DiscoverItem; className?: string }) {
  const [hasFailed, setHasFailed] = useState(false);
  const source = hasFailed ? null : fileUrl(item.header_path ?? item.cover_path);
  return (
    <div className={cx("overflow-hidden bg-surface-raised", className)}>
      {source && (
        <img
          src={source}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setHasFailed(true)}
          className="h-full w-full object-cover"
        />
      )}
    </div>
  );
}

function PriceTag({ item }: { item: DiscoverItem }) {
  const { locale, t } = useI18n();
  const discount = item.price?.discount_percent ?? 0;
  return (
    <span className="flex items-center gap-2 tabular-nums">
      {discount > 0 && (
        <span className="rounded-sm bg-success px-1.5 py-0.5 font-semibold text-canvas text-xs">
          -{discount}%
        </span>
      )}
      <span className="text-fg text-sm">{itemCaption(item, locale, t)}</span>
    </span>
  );
}

/**
 * The front page's lead: one large game with why it was picked, and the
 * next picks beside it. Hovering or focusing a pick shows it in the large
 * slot; it never changes on its own.
 */
export function Spotlight({ items }: { items: DiscoverItem[] }) {
  const { t } = useI18n();
  const picks = items.slice(0, SPOTLIGHT_SIZE);
  const [selectedKey, setSelectedKey] = useState(picks[0]?.key ?? null);
  const selected = picks.find((item) => item.key === selectedKey) ?? picks[0];
  if (!selected) return null;
  const reason = matchExplanation(selected, t);

  return (
    <section aria-labelledby="spotlight-heading" className="flex flex-col gap-4">
      <h2 id="spotlight-heading" className="font-semibold text-fg text-xl">
        {t("discover-spotlight")}
      </h2>
      <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_18rem]">
        <ItemLink
          item={selected}
          className="group relative block overflow-hidden rounded-lg border border-border outline-none focus-visible:ring-2 focus-visible:ring-focus"
        >
          <Wide item={selected} className="aspect-[460/215] w-full" />
          <div className="absolute inset-x-0 bottom-0 flex flex-col gap-2 bg-gradient-to-t from-scrim to-transparent p-6 pt-16">
            <p className="font-semibold text-2xl text-fg">{selected.title}</p>
            {reason && <p className="text-fg-muted">{reason}</p>}
            <div className="flex flex-wrap items-center gap-3">
              {selected.genres.slice(0, 3).map((genre) => (
                <Badge key={genre}>{genre}</Badge>
              ))}
              {selected.is_wishlisted && (
                <Badge tone="info" icon={Heart}>
                  {t("discover-wishlisted")}
                </Badge>
              )}
              <span className="ml-auto flex items-center gap-4">
                <PriceTag item={selected} />
                <span className={buttonClasses("secondary", "sm")}>
                  {t("discover-view")}
                  <ArrowRight aria-hidden size={14} />
                </span>
              </span>
            </div>
          </div>
        </ItemLink>
        <ol className="flex flex-col gap-2" aria-label={t("discover-spotlight-picks")}>
          {picks.map((item) => (
            <li key={item.key}>
              <ItemLink
                item={item}
                onFocus={() => setSelectedKey(item.key)}
                className={cx(
                  "flex items-center gap-3 rounded-md p-2 outline-none focus-visible:ring-2 focus-visible:ring-focus",
                  item.key === selected.key
                    ? "bg-surface-raised text-fg"
                    : "text-fg-muted hover:bg-surface-hover",
                )}
              >
                <Wide item={item} className="aspect-[460/215] w-24 shrink-0 rounded-sm" />
                <span className="line-clamp-2 text-sm">{item.title}</span>
              </ItemLink>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}

function columnTitle(t: Translate, kind: (typeof COLUMN_KINDS)[number]): string {
  return t(`discover-column-${kind}`);
}

/** Top sellers, new releases and specials side by side, five each. */
export function RankedColumns({ rows }: { rows: DiscoverRow[] }) {
  const { t } = useI18n();
  const columns = COLUMN_KINDS.flatMap((kind) => {
    const row = rows.find((candidate) => candidate.kind === kind);
    return row && row.items.length > 0 ? [{ kind, items: row.items.slice(0, COLUMN_SIZE) }] : [];
  });
  if (columns.length === 0) return null;
  return (
    <div className="grid gap-6 md:grid-cols-3">
      {columns.map(({ kind, items }) => (
        <section key={kind} aria-labelledby={`column-${kind}`} className="flex flex-col gap-3">
          <h2 id={`column-${kind}`} className="font-semibold text-fg text-lg">
            {columnTitle(t, kind)}
          </h2>
          <ol className="flex flex-col gap-2">
            {items.map((item) => (
              <li key={item.key}>
                <ItemLink
                  item={item}
                  className="flex items-center gap-3 rounded-md border border-border bg-surface/85 p-2 outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
                >
                  <Wide item={item} className="aspect-[460/215] w-28 shrink-0 rounded-sm" />
                  <span className="flex min-w-0 flex-1 flex-col gap-1">
                    <span className="truncate text-fg text-sm">{item.title}</span>
                    <PriceTag item={item} />
                  </span>
                </ItemLink>
              </li>
            ))}
          </ol>
        </section>
      ))}
    </div>
  );
}

/** Giveaways in their own block, with when each ends. */
export function FreeNow({ items }: { items: DiscoverItem[] }) {
  const { locale, t } = useI18n();
  if (items.length === 0) return null;
  return (
    <section
      aria-labelledby="free-now-heading"
      className="flex flex-col gap-4 rounded-lg border border-border bg-surface/85 p-6"
    >
      <h2 id="free-now-heading" className="flex items-center gap-2 font-semibold text-fg text-xl">
        <Gift aria-hidden size={20} className="text-accent" />
        {t("discover-free-now")}
      </h2>
      <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {items.map((item) => (
          <li key={item.key}>
            <ItemLink
              item={item}
              className="group flex flex-col gap-2 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus"
            >
              <Wide
                item={item}
                className="aspect-[460/215] w-full rounded-md border border-border group-hover:border-border-strong"
              />
              <span className="truncate text-fg">{item.title}</span>
              <span className="text-fg-muted text-sm">
                {item.free_until !== null
                  ? t("discover-free-until", {
                      date: new Date(item.free_until * 1000).toLocaleDateString(locale, {
                        month: "short",
                        day: "numeric",
                      }),
                    })
                  : t("discover-free")}
              </span>
            </ItemLink>
          </li>
        ))}
      </ul>
    </section>
  );
}

export const SPOTLIGHT_ROW_KINDS = new Set<string>(["free_now", ...COLUMN_KINDS]);
export { SPOTLIGHT_SIZE };
