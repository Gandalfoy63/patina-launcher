import type { Feature } from "@patina/bindings/Feature";
import type { FeatureKind } from "@patina/bindings/FeatureKind";
import type { Platform } from "@patina/bindings/Platform";
import type { TasteEntry } from "@patina/bindings/TasteEntry";
import { Button, cx, EmptyState, glideList, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Ban, Fingerprint, Heart, Plus, RotateCcw } from "lucide-react";
import { useState } from "react";
import { DiscoverCard } from "../../components/DiscoverCard";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { type Translate, useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { platformLabel } from "../../lib/labels";
import { invalidateDiscover, keys } from "../../lib/queries";
import { FavouritePicker } from "./FavouritePicker";

const KINDS: FeatureKind[] = ["genre", "tag", "platform", "era"];
const ENTRIES_PER_KIND = 12;
const SKELETON_FAVOURITES = 6;
const SKELETON_GROUPS = 2;
const LIKE = 1;
const MUTE = -1;

const FAVOURITE_GRID = "grid grid-cols-[repeat(auto-fill,minmax(8rem,1fr))] gap-4";

export function featureLabel(t: Translate, feature: Feature): string {
  if (feature.kind === "platform") return platformLabel(t, feature.value as Platform);
  return feature.value.charAt(0).toUpperCase() + feature.value.slice(1);
}

export function TasteProfile() {
  const { t } = useI18n();
  const client = useQueryClient();
  const taste = useQuery({ queryKey: keys.taste, queryFn: api.getTaste });
  const [isPicking, setIsPicking] = useState(false);
  const removeFavourite = useMutation({
    mutationFn: (key: string) => api.setFavourite({ key, is_favourite: false }),
    onSuccess: () => invalidateDiscover(client),
  });

  // Until the list comes back without it: the mutation ends a moment before.
  const isRemoving = (key: string) =>
    removeFavourite.variables === key &&
    (removeFavourite.isPending ||
      (removeFavourite.isSuccess && taste.dataUpdatedAt <= removeFavourite.submittedAt));

  if (taste.isPending) {
    return (
      <div className="flex flex-col gap-10" aria-busy="true">
        <div className="flex flex-col gap-3">
          <Skeleton className="h-12 w-72 max-w-full" />
          <div className={FAVOURITE_GRID}>
            {Array.from({ length: SKELETON_FAVOURITES }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="aspect-[2/3] w-full" />
            ))}
          </div>
        </div>
        <div className="flex flex-col gap-3">
          <Skeleton className="h-12 w-72 max-w-full" />
          <div className="grid gap-6 lg:grid-cols-2">
            {Array.from({ length: SKELETON_GROUPS }, (_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
              <Skeleton key={index} className="h-72 rounded-lg" />
            ))}
          </div>
        </div>
      </div>
    );
  }
  if (taste.isLoadingError) {
    return <QueryError error={taste.error} onRetry={() => void taste.refetch()} />;
  }

  const { entries, favourites } = taste.data;
  return (
    <div className="list-in flex animate-none flex-col gap-10">
      <section aria-labelledby="favourites-heading" className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-4">
          <div>
            <h2 id="favourites-heading" className="font-semibold text-fg text-lg">
              {t("taste-favourites")}
            </h2>
            <p className="text-fg-muted">{t("taste-favourites-description")}</p>
          </div>
          <Button variant="secondary" icon={Plus} onClick={() => setIsPicking(true)}>
            {t("action-pick-favourites")}
          </Button>
        </div>
        {favourites.length === 0 ? (
          <EmptyState icon={Heart} title={t("taste-favourites-empty")} />
        ) : (
          <ul ref={glideList} className={FAVOURITE_GRID}>
            {favourites.map((item) => (
              <li
                key={item.key}
                className={cx(
                  "flex flex-col gap-2 transition-opacity duration-(--duration-base) ease-standard",
                  isRemoving(item.key) && "opacity-40",
                )}
              >
                <DiscoverCard item={item} />
                <Button
                  variant="ghost"
                  size="sm"
                  isLoading={removeFavourite.isPending && removeFavourite.variables === item.key}
                  onClick={() => removeFavourite.mutate(item.key)}
                >
                  {t("action-remove")}
                </Button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-labelledby="taste-heading" className="flex flex-col gap-3">
        <div>
          <h2 id="taste-heading" className="font-semibold text-fg text-lg">
            {t("taste-learned")}
          </h2>
          <p className="text-fg-muted">{t("taste-learned-description")}</p>
        </div>
        {entries.length === 0 ? (
          <EmptyState
            icon={Fingerprint}
            title={t("taste-empty-title")}
            description={t("taste-empty-description")}
          />
        ) : (
          <div className="grid gap-6 lg:grid-cols-2">
            {KINDS.map((kind) => (
              <TasteGroup
                key={kind}
                kind={kind}
                entries={entries.filter((entry) => entry.feature.kind === kind)}
              />
            ))}
          </div>
        )}
      </section>

      <FavouritePicker isOpen={isPicking} onClose={() => setIsPicking(false)} />
    </div>
  );
}

function TasteGroup({ kind, entries }: { kind: FeatureKind; entries: TasteEntry[] }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const setWeight = useMutation({
    mutationFn: ({ feature, weight }: { feature: Feature; weight: number | null }) =>
      api.setTasteWeight(feature, weight),
    onSuccess: () => invalidateDiscover(client),
  });
  // Strongest likes first, then the dislikes, so muted items stay visible to undo.
  const shown = [
    ...entries.filter((entry) => entry.weight > 0).slice(0, ENTRIES_PER_KIND),
    ...entries.filter((entry) => entry.weight < 0),
  ];
  if (entries.length === 0) return null;
  return (
    <section
      aria-label={t(`taste-kind-${kind}`)}
      className="rounded-lg border border-border bg-surface/85 p-4"
    >
      <h3 className="mb-3 font-semibold text-fg">{t(`taste-kind-${kind}`)}</h3>
      {/* A liked feature moves up its list and a muted one down: they glide there. */}
      <ul ref={glideList} className="flex flex-col gap-2">
        {shown.map((entry) => (
          <li
            key={`${entry.feature.kind}:${entry.feature.value}`}
            className="flex items-center gap-3"
          >
            <span className="w-40 truncate text-fg">{featureLabel(t, entry.feature)}</span>
            <WeightBar weight={entry.weight} />
            <div className="flex gap-1">
              <WeightButton
                label={t("action-like")}
                icon={Heart}
                isActive={entry.is_adjusted && entry.weight === LIKE}
                onClick={() => setWeight.mutate({ feature: entry.feature, weight: LIKE })}
              />
              <WeightButton
                label={t("action-mute")}
                icon={Ban}
                isActive={entry.is_adjusted && entry.weight === MUTE}
                onClick={() => setWeight.mutate({ feature: entry.feature, weight: MUTE })}
              />
              <WeightButton
                label={t("action-reset")}
                icon={RotateCcw}
                isActive={false}
                isDisabled={!entry.is_adjusted}
                onClick={() => setWeight.mutate({ feature: entry.feature, weight: null })}
              />
            </div>
          </li>
        ))}
      </ul>
      {setWeight.isError && (
        <p role="alert" className="reveal-in mt-2 text-danger">
          {describeError(t, setWeight.error)}
        </p>
      )}
    </section>
  );
}

/** From -1 to 1: liked features fill right in the accent, disliked fill left in red. */
function WeightBar({ weight }: { weight: number }) {
  return (
    <div className="relative h-2 flex-1 overflow-hidden rounded-sm bg-surface-raised" aria-hidden>
      <div className="absolute inset-y-0 left-1/2 w-px bg-border-strong" />
      <WeightFill amount={Math.max(0, -weight)} className="left-0 origin-right bg-danger" />
      <WeightFill amount={Math.max(0, weight)} className="left-1/2 origin-left bg-accent" />
    </div>
  );
}

/** Half of the bar, scaled to its share: one side shrinks as the other grows. */
function WeightFill({ amount, className }: { amount: number; className: string }) {
  return (
    <div
      style={{ transform: `scaleX(${Math.min(1, amount)})` }}
      className={cx(
        "absolute inset-y-0 w-1/2 transition-transform duration-(--duration-slow) ease-standard",
        amount > 0 && "taste-bar",
        className,
      )}
    />
  );
}

type WeightButtonProps = {
  label: string;
  icon: typeof Heart;
  isActive: boolean;
  isDisabled?: boolean;
  onClick: () => void;
};

function WeightButton({ label, icon: Icon, isActive, isDisabled, onClick }: WeightButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={isActive}
      disabled={isDisabled}
      onClick={onClick}
      className={cx(
        "flex size-7 items-center justify-center rounded-sm outline-none transition-[color,background-color,opacity,scale] duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus active:scale-[0.94] disabled:opacity-40",
        isActive
          ? "bg-accent text-on-accent"
          : "text-fg-muted hover:bg-surface-hover hover:text-fg",
      )}
    >
      <Icon
        aria-hidden
        size={14}
        className={cx(
          "transition-[scale] duration-(--motion-pop) ease-(--ease-spring)",
          isActive && "scale-[1.15]",
        )}
      />
    </button>
  );
}
