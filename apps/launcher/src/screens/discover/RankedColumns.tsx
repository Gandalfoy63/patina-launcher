import type { StoreList } from "@patina/bindings/StoreList";
import { Skeleton } from "@patina/ui";
import { StoreHoverCard } from "../../components/StoreHoverCard";
import { listHref } from "../../components/store/categories";
import { Capsule, ItemLink, PriceBlock, ReviewLine } from "../../components/store/parts";
import { useStorePreview } from "../../components/store/useStorePreview";
import { useT } from "../../i18n/I18nProvider";
import { EMPTY_STORE_QUERY } from "../../lib/storeQuery";
import { SectionHeader } from "./SectionHeader";

/** Entries in each column, as in Steam's and Epic's top lists. */
export const COLUMN_SIZE = 6;

/**
 * The top of one store list. Numbers promise the real order, so the games come
 * from the list itself: Discover's own rows change theirs to show other games.
 */
function RankedColumn({ list }: { list: StoreList }) {
  const t = useT();
  const { data, isPending } = useStorePreview({ ...EMPTY_STORE_QUERY, list });
  const items = data?.items.slice(0, COLUMN_SIZE) ?? [];
  // Its page tells what went wrong; Discover goes on without it.
  if (!isPending && items.length === 0) return null;
  return (
    <section
      aria-labelledby={`column-${list}`}
      aria-busy={isPending}
      className="flex min-w-0 flex-col gap-2 rounded-lg border border-border bg-surface/85 p-3"
    >
      <div className="px-2 pt-1">
        <SectionHeader
          id={`column-${list}`}
          title={t(`store-category-${list}`)}
          href={listHref(list)}
        />
      </div>
      <ol className="flex flex-col">
        {isPending &&
          Array.from({ length: COLUMN_SIZE }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <li key={index} className="flex h-19 items-center gap-3 p-2">
              <Skeleton className="ml-8 aspect-[460/215] w-24 shrink-0 2xl:w-28" />
              <Skeleton className="h-4 flex-1" />
            </li>
          ))}
        {items.map((item, index) => (
          <li key={item.key}>
            <StoreHoverCard item={item}>
              <ItemLink
                item={item}
                className="flex h-19 items-center gap-3 rounded-md p-2 outline-none transition-colors duration-(--duration-fast) ease-standard hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
              >
                <span className="w-5 shrink-0 text-right font-semibold text-fg-subtle text-lg tabular-nums">
                  {index + 1}
                </span>
                <Capsule
                  item={item}
                  className="aspect-[460/215] w-24 shrink-0 rounded-sm 2xl:w-28"
                />
                <span className="flex min-w-0 flex-1 flex-col gap-1">
                  <span className="truncate text-fg text-sm">{item.title}</span>
                  <ReviewLine item={item} isShort />
                  <span className="flex">
                    <PriceBlock item={item} compact />
                  </span>
                </span>
              </ItemLink>
            </StoreHoverCard>
          </li>
        ))}
      </ol>
    </section>
  );
}

/** The store's charts side by side. */
export function RankedColumns({ lists }: { lists: StoreList[] }) {
  if (lists.length === 0) return null;
  return (
    <div className="grid gap-4 empty:hidden xl:auto-cols-fr xl:grid-flow-col">
      {lists.map((list) => (
        <RankedColumn key={list} list={list} />
      ))}
    </div>
  );
}
