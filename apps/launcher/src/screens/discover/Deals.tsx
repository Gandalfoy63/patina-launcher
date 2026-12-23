import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { Price } from "@patina/bindings/Price";
import { cx } from "@patina/ui";
import { Tag } from "lucide-react";
import { StoreCardFrame } from "../../components/DiscoverCard";
import { listHref } from "../../components/store/categories";
import { Capsule, ReviewLine } from "../../components/store/parts";
import { useI18n, useT } from "../../i18n/I18nProvider";
import { formatPrice } from "../../lib/format";
import { fileUrl } from "../../lib/ipc";
import { SectionHeader } from "./SectionHeader";

/** One large deal over two lines of four, and a full line under it. */
const DEAL_COUNT = 9;

/** The discount first and large, then both prices. */
function DealPrice({ price, isLarge }: { price: Price; isLarge: boolean }) {
  const { locale } = useI18n();
  return (
    <span className="flex shrink-0 items-center gap-3 tabular-nums">
      <span
        className={cx(
          "rounded-sm bg-success px-2 font-semibold text-canvas",
          isLarge ? "text-2xl" : "text-lg",
        )}
      >
        -{price.discount_percent}%
      </span>
      <span className="flex flex-col leading-tight">
        <s className="text-fg-subtle text-xs">
          {formatPrice(locale, price.original_cents, price.currency)}
        </s>
        <span className={cx("font-semibold text-fg", isLarge ? "text-lg" : "text-base")}>
          {formatPrice(locale, price.final_cents, price.currency)}
        </span>
      </span>
    </span>
  );
}

function DealCard({ item, isLarge }: { item: DiscoverItem; isLarge: boolean }) {
  const hero = isLarge ? fileUrl(item.hero_path) : null;
  if (!item.price) return null;
  return (
    <StoreCardFrame item={item} feedbackClassName="top-2 right-2" className="h-full">
      <div className="flex h-full flex-col overflow-hidden rounded-md border border-border bg-surface/85 transition-colors duration-(--duration-fast) ease-standard group-hover:border-border-strong">
        {hero ? (
          // Fills what the small cards beside it leave, so both sides end together.
          <div data-still-images className="relative min-h-44 flex-1 bg-surface-raised">
            <img
              src={hero}
              alt=""
              draggable={false}
              className="absolute inset-0 h-full w-full object-cover"
            />
          </div>
        ) : (
          <Capsule
            item={item}
            className={isLarge ? "aspect-[460/215] flex-1" : "aspect-[460/215]"}
          />
        )}
        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 p-3">
          <span className="flex min-w-0 flex-1 basis-32 flex-col gap-1">
            <span className={cx("truncate text-fg", isLarge && "font-semibold text-lg")}>
              {item.title}
            </span>
            <ReviewLine item={item} isShort={!isLarge} className="h-4" />
          </span>
          <DealPrice price={item.price} isLarge={isLarge} />
        </div>
      </div>
    </StoreCardFrame>
  );
}

/** The best reductions of the moment, readable from their price alone. */
export function Deals({ items }: { items: DiscoverItem[] }) {
  const t = useT();
  const deals = items.filter((item) => (item.price?.discount_percent ?? 0) > 0);
  const shown = deals.slice(0, DEAL_COUNT);
  if (shown.length === 0) return null;
  return (
    <section aria-labelledby="deals-heading" className="flex flex-col gap-3">
      <SectionHeader
        id="deals-heading"
        icon={Tag}
        title={t("discover-deals")}
        href={listHref("deals")}
      />
      <ul className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        {shown.map((item, index) => (
          <li key={item.key} className={cx("min-w-0", index === 0 && "col-span-2 row-span-2")}>
            <DealCard item={item} isLarge={index === 0} />
          </li>
        ))}
      </ul>
    </section>
  );
}
