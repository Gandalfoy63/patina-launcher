import type { Feature } from "@patina/bindings/Feature";
import type { FeatureKind } from "@patina/bindings/FeatureKind";
import type { Platform } from "@patina/bindings/Platform";
import type { TasteEntry } from "@patina/bindings/TasteEntry";
import { Button, cx, EmptyState, Skeleton } from "@patina/ui";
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
const LIKE = 1;
const MUTE = -1;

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

  if (taste.isPending) {
    return (
      <div className="flex flex-col gap-4" aria-busy="true">
        <Skeleton className="h-6 w-48" />
        <Skeleton className="h-40 w-full" />
      </div>
    );
  }
  if (taste.isError) {
    return <QueryError error={taste.error} onRetry={() => void taste.refetch()} />;
  }

  const { entries, favourites } = taste.data;
  return (
    <div className="flex flex-col gap-10">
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
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(8rem,1fr))] gap-4">
            {favourites.map((item) => (
              <li key={item.key} className="flex flex-col gap-2">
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
  if (entries.length === 0) return null;
  // Strongest likes first, then the dislikes, so muted items stay visible to undo.
  const shown = [
    ...entries.filter((entry) => entry.weight > 0).slice(0, ENTRIES_PER_KIND),
    ...entries.filter((entry) => entry.weight < 0),
  ];
  return (
    <section
      aria-label={t(`taste-kind-${kind}`)}
      className="rounded-lg border border-border bg-surface/85 p-4"
    >
      <h3 className="mb-3 font-semibold text-fg">{t(`taste-kind-${kind}`)}</h3>
      <ul className="flex flex-col gap-2">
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
        <p role="alert" className="mt-2 text-danger">
          {describeError(t, setWeight.error)}
        </p>
      )}
    </section>
  );
}

/** From -1 to 1: liked features fill right in the accent, disliked fill left in red. */
function WeightBar({ weight }: { weight: number }) {
  const percent = Math.round(Math.abs(weight) * 50);
  return (
    <div className="relative h-2 flex-1 overflow-hidden rounded-sm bg-surface-raised" aria-hidden>
      <div className="absolute inset-y-0 left-1/2 w-px bg-border-strong" />
      <div
        className={cx("absolute inset-y-0", weight >= 0 ? "left-1/2 bg-accent" : "bg-danger")}
        style={weight >= 0 ? { width: `${percent}%` } : { width: `${percent}%`, right: "50%" }}
      />
    </div>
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
        "flex size-7 items-center justify-center rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-focus disabled:opacity-40",
        isActive
          ? "bg-accent text-on-accent"
          : "text-fg-muted hover:bg-surface-hover hover:text-fg",
      )}
    >
      <Icon aria-hidden size={14} />
    </button>
  );
}
