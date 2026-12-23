import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { Heart } from "lucide-react";
import { memo } from "react";
import { useI18n } from "../../i18n/I18nProvider";
import { StoreCardFrame } from "../DiscoverCard";
import { Capsule, PriceBlock, ReviewLine } from "./parts";

/** A store game as a wide capsule, with its price in a line of its own. */
export const WideCard = memo(function WideCard({ item }: { item: DiscoverItem }) {
  const { t } = useI18n();
  return (
    <StoreCardFrame item={item} feedbackClassName="top-2 right-2">
      <div data-cursor-box className="relative">
        <Capsule
          item={item}
          className="aspect-[460/215] rounded-md border border-border transition-colors duration-(--duration-fast) ease-standard group-hover:border-border-strong"
        />
        {item.is_wishlisted && (
          <Heart
            aria-label={t("discover-wishlisted")}
            size="1rem"
            className="absolute top-2 left-2 fill-accent text-accent"
          />
        )}
      </div>
      <p className="mt-2 truncate text-fg">{item.title}</p>
      {/* A set height: a card with a discount is no taller than one without. */}
      <div className="mt-1 flex h-10 items-start justify-between gap-3">
        <ReviewLine item={item} isShort className="h-6" />
        <span className="ml-auto flex shrink-0">
          <PriceBlock item={item} />
        </span>
      </div>
    </StoreCardFrame>
  );
});
