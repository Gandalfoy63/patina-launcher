import { EmptyState, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { Heart } from "lucide-react";
import { DiscoverCard } from "../../components/DiscoverCard";
import { QueryError } from "../../components/ErrorMessage";
import { useT } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys } from "../../lib/queries";

const GRID = "grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-4";
const SKELETON_COUNT = 8;

export function Wishlist() {
  const t = useT();
  const wishlist = useQuery({ queryKey: keys.wishlist, queryFn: api.getWishlist });

  if (wishlist.isPending) {
    return (
      <div className={GRID} aria-busy="true">
        {Array.from({ length: SKELETON_COUNT }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <Skeleton key={index} className="aspect-[2/3] w-full" />
        ))}
      </div>
    );
  }
  if (wishlist.isError) {
    return <QueryError error={wishlist.error} onRetry={() => void wishlist.refetch()} />;
  }
  if (wishlist.data.length === 0) {
    return (
      <EmptyState
        className="mt-16"
        icon={Heart}
        title={t("wishlist-empty-title")}
        description={t("wishlist-empty-description")}
      />
    );
  }
  return (
    <ul className={GRID}>
      {wishlist.data.map((item) => (
        <li key={item.key}>
          <DiscoverCard item={item} />
        </li>
      ))}
    </ul>
  );
}
