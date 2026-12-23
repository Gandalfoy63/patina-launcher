import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import { Button, cx, Dialog, EmptyState, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Gamepad2 } from "lucide-react";
import { useState } from "react";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useT } from "../../i18n/I18nProvider";
import { api, fileUrl } from "../../lib/ipc";
import { invalidateDiscover, keys } from "../../lib/queries";

/** Enough to fill the dialog, which would grow and move when the games arrive. */
const SKELETON_COUNT = 24;
const GRID = "grid grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-3";

/**
 * Games to mark as favourites: the most played owned games, then store top
 * sellers. Each press saves at once, so there is nothing to confirm.
 */
export function FavouriteGrid() {
  const t = useT();
  const client = useQueryClient();
  const candidates = useQuery({
    queryKey: keys.favouriteCandidates,
    queryFn: api.getFavouriteCandidates,
  });
  const taste = useQuery({ queryKey: keys.taste, queryFn: api.getTaste });
  const toggle = useMutation({
    mutationFn: ({ key, isFavourite }: { key: string; isFavourite: boolean }) =>
      api.setFavourite({ key, is_favourite: isFavourite }),
    onSuccess: () => invalidateDiscover(client),
  });

  if (candidates.isPending || taste.isPending) {
    return (
      <div className={GRID} aria-busy="true">
        {Array.from({ length: SKELETON_COUNT }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <Skeleton key={index} className="aspect-[2/3] w-full" />
        ))}
      </div>
    );
  }
  if (candidates.isLoadingError) {
    return <QueryError error={candidates.error} onRetry={() => void candidates.refetch()} />;
  }
  if (taste.isLoadingError) {
    return <QueryError error={taste.error} onRetry={() => void taste.refetch()} />;
  }
  if (candidates.data.length === 0) {
    return (
      <EmptyState
        icon={Gamepad2}
        title={t("favourites-none-title")}
        description={t("favourites-none-description")}
      />
    );
  }
  const chosen = new Set(taste.data.favourites.map((item) => item.key));
  return (
    <div className="flex flex-col gap-3">
      <ul className={cx(GRID, "fade-in")}>
        {candidates.data.map((item) => (
          <li key={item.key}>
            <FavouriteTile
              item={item}
              isChosen={chosen.has(item.key)}
              onToggle={() => toggle.mutate({ key: item.key, isFavourite: !chosen.has(item.key) })}
            />
          </li>
        ))}
      </ul>
      {toggle.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, toggle.error)}
        </p>
      )}
    </div>
  );
}

function FavouriteTile({
  item,
  isChosen,
  onToggle,
}: {
  item: DiscoverItem;
  isChosen: boolean;
  onToggle: () => void;
}) {
  const [hasFailed, setHasFailed] = useState(false);
  const source = hasFailed ? null : fileUrl(item.cover_path);
  return (
    <button
      type="button"
      aria-pressed={isChosen}
      title={item.title}
      onClick={onToggle}
      className={cx(
        "relative block aspect-[2/3] w-full overflow-hidden rounded-md border-2 bg-surface-raised text-left outline-none transition-[border-color,scale] duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 focus-visible:ring-offset-canvas active:scale-[0.97]",
        isChosen ? "border-accent" : "border-transparent hover:border-border-strong",
      )}
    >
      {source ? (
        <img
          src={source}
          alt=""
          loading="lazy"
          onError={() => setHasFailed(true)}
          className="h-full w-full object-cover"
        />
      ) : (
        <span className="flex h-full items-end p-2 font-semibold text-fg-muted text-sm">
          {item.title}
        </span>
      )}
      <span className="sr-only">{item.title}</span>
      {/* Always there, so it lands when chosen and leaves when not. */}
      <span
        aria-hidden
        className={cx(
          "absolute top-1.5 right-1.5 flex size-6 items-center justify-center rounded-sm bg-accent text-on-accent transition-[opacity,scale] duration-(--motion-pop)",
          isChosen
            ? "scale-100 opacity-100 ease-(--ease-spring)"
            : "scale-50 opacity-0 ease-standard",
        )}
      >
        <Check size={14} />
      </span>
    </button>
  );
}

export function FavouritePicker({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const t = useT();
  return (
    <Dialog
      isOpen={isOpen}
      size="lg"
      title={t("action-pick-favourites")}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <Button data-autofocus onClick={onClose}>
          {t("action-done")}
        </Button>
      }
    >
      <p className="mb-4 text-fg-muted">{t("favourites-help")}</p>
      <div className="max-h-[60vh] overflow-y-auto p-1">
        <FavouriteGrid />
      </div>
    </Dialog>
  );
}
