import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { matchExplanation } from "../../components/DiscoverCard";
import { ItemLink, PriceBlock, ReviewLine } from "../../components/store/parts";
import { useI18n } from "../../i18n/I18nProvider";
import { fileUrl } from "../../lib/ipc";

/**
 * Discover's lead in Big Picture: the picks as large as a cinema poster, one
 * step of the stick apart. Nothing to hover and no small print, unlike the
 * desktop's spotlight.
 */
export function FeaturedRow({ items }: { items: DiscoverItem[] }) {
  const { t } = useI18n();
  if (items.length === 0) return null;
  return (
    <section aria-labelledby="featured-heading" className="min-w-0">
      <h2 id="featured-heading" className="mb-3 font-semibold text-fg text-xl">
        {t("discover-spotlight")}
      </h2>
      <ul
        data-card-list
        data-still-images
        className="-mx-2 -mt-2 flex gap-4 overflow-x-auto px-2 pt-2 pb-2"
      >
        {items.map((item) => {
          const art = fileUrl(item.hero_path ?? item.header_path ?? item.cover_path);
          const reason = matchExplanation(item, t);
          return (
            <li key={item.key} className="w-[38rem] shrink-0">
              <ItemLink
                item={item}
                className="relative block aspect-[16/9] overflow-hidden rounded-lg bg-surface-raised outline-none"
              >
                {art && (
                  <img
                    src={art}
                    alt=""
                    draggable={false}
                    className="absolute inset-0 h-full w-full object-cover"
                  />
                )}
                {/* The cover scrim: the words stay readable over any art. */}
                <span className="absolute inset-0 bg-gradient-to-t from-canvas via-canvas/40 to-transparent" />
                <span className="absolute inset-x-0 bottom-0 flex items-end justify-between gap-6 p-6">
                  <span className="flex min-w-0 flex-col gap-1">
                    <span className="truncate font-semibold text-2xl text-fg">{item.title}</span>
                    {reason && <span className="line-clamp-2 text-fg-muted">{reason}</span>}
                    <ReviewLine item={item} />
                  </span>
                  <PriceBlock item={item} />
                </span>
              </ItemLink>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
