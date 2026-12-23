import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { Gift } from "lucide-react";
import { listHref } from "../../components/store/categories";
import { Capsule, ItemLink } from "../../components/store/parts";
import { useI18n } from "../../i18n/I18nProvider";
import { formatDate } from "../../lib/format";
import { SectionHeader } from "./SectionHeader";

/** Giveaways in their own block, with when each ends. */
export function FreeGames({ items }: { items: DiscoverItem[] }) {
  const { locale, t } = useI18n();
  if (items.length === 0) return null;
  return (
    <section
      aria-labelledby="free-now-heading"
      className="flex flex-col gap-4 rounded-lg border border-border bg-surface/85 p-6"
    >
      <SectionHeader
        id="free-now-heading"
        icon={Gift}
        title={t("discover-free-now")}
        href={listHref("free")}
      />
      <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {items.map((item) => (
          <li key={item.key} className="min-w-0">
            <ItemLink
              item={item}
              className="group flex flex-col gap-1 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus"
            >
              <Capsule
                item={item}
                className="mb-1 aspect-[460/215] w-full rounded-md border border-border group-hover:border-border-strong"
              />
              <span className="truncate text-fg">{item.title}</span>
              <span className="text-fg-muted text-sm">
                {item.free_until !== null
                  ? t("discover-free-until", { date: formatDate(locale, item.free_until) })
                  : t("discover-free")}
              </span>
            </ItemLink>
          </li>
        ))}
      </ul>
    </section>
  );
}
