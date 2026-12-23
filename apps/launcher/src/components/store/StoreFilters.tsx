import type { StoreQuery } from "@patina/bindings/StoreQuery";
import type { StoreTag } from "@patina/bindings/StoreTag";
import { Button, Checkbox, cx, Input, Skeleton } from "@patina/ui";
import { Check, RotateCw } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import { type Translate, useI18n } from "../../i18n/I18nProvider";
import { PLAY_MODES } from "../../lib/multiplayer";
import { STORE_SORTS } from "../../lib/storeQuery";
import { describeError } from "../ErrorMessage";
import { priceLabel, yearsLabel } from "./filterLabels";
import { useBrowseMenu } from "./useBrowseMenu";
import type { ChangeFilters } from "./useStoreFilters";

const PRICE_STEPS_CENTS = [0, 500, 1000, 2000, 4000];
/** The store does not say how many play on one machine: that one would find nothing. */
const STORE_PLAY_MODES = PLAY_MODES.filter((mode) => mode !== "local_four");
const DISCOUNT_STEPS = [25, 50, 75, 90];
const POSITIVE_STEPS = [70, 80, 90, 95];
/** Tags shown before anything is typed, and at most for what is typed. */
const SHOWN_TAGS = 14;
const SKELETON_TAGS = 8;

type YearSpan = { from: number | null; to: number | null };

function yearSpans(): YearSpan[] {
  const year = new Date().getFullYear();
  return [
    { from: year, to: year },
    { from: year - 2, to: null },
    { from: 2010, to: 2019 },
    { from: 2000, to: 2009 },
    { from: null, to: 1999 },
  ];
}

/** One choice of a filter. A plain button, so a controller presses it like any other. */
function Choice({
  isOn,
  onPress,
  children,
}: {
  isOn: boolean;
  onPress: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-pressed={isOn}
      onClick={onPress}
      className={cx(
        "inline-flex min-h-8 max-w-full items-center gap-1 rounded-sm border px-2 text-left text-sm outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
        isOn
          ? "border-accent bg-surface-hover text-fg"
          : "border-border bg-surface-raised text-fg-muted in-[dialog]:bg-surface hover:bg-surface-hover hover:text-fg",
      )}
    >
      {isOn && <Check aria-hidden size="0.875rem" className="shrink-0 text-accent" />}
      <span className="truncate">{children}</span>
    </button>
  );
}

function FilterGroup({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset's legend does not lay out as a heading
    <div role="group" aria-labelledby={id} className="flex flex-col gap-2">
      <h3 id={id} className="font-semibold text-fg">
        {title}
      </h3>
      {children}
    </div>
  );
}

const CHOICES = "flex flex-wrap gap-2";

function TagFilter({ query, change }: { query: StoreQuery; change: ChangeFilters }) {
  const { t } = useI18n();
  const menu = useBrowseMenu();
  const [text, setText] = useState("");

  if (menu.isPending) {
    return (
      <div className={CHOICES} aria-busy="true">
        {Array.from({ length: SKELETON_TAGS }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <Skeleton key={index} className="h-8 w-20" />
        ))}
      </div>
    );
  }
  if (menu.isLoadingError) {
    return (
      <div role="alert" className="flex flex-col items-start gap-2 text-fg-muted">
        <p>{describeError(t, menu.error)}</p>
        <Button size="sm" icon={RotateCw} onClick={() => void menu.refetch()}>
          {t("action-retry")}
        </Button>
      </div>
    );
  }

  const { genres, tags } = menu.data;
  const all = [...genres, ...tags.filter((tag) => !genres.some(({ id }) => id === tag.id))];
  const typed = text.trim().toLowerCase();
  const isChosen = ({ id }: StoreTag) => query.tags.includes(id);
  const matching = typed ? all.filter((tag) => tag.name.toLowerCase().includes(typed)) : all;
  // The chosen ones stay in reach, whatever is typed.
  const shown = [
    ...all.filter(isChosen),
    ...matching.filter((tag) => !isChosen(tag)).slice(0, SHOWN_TAGS),
  ];
  const toggle = (tag: StoreTag) =>
    change({
      tags: isChosen(tag) ? query.tags.filter((id) => id !== tag.id) : [...query.tags, tag.id],
    });

  return (
    <>
      <Input
        type="search"
        value={text}
        aria-label={t("browse-tags-search")}
        placeholder={t("browse-tags-search")}
        onChange={(event) => setText(event.target.value)}
      />
      <div className={CHOICES}>
        {shown.map((tag) => (
          <Choice key={tag.id} isOn={isChosen(tag)} onPress={() => toggle(tag)}>
            {tag.name}
          </Choice>
        ))}
      </div>
      {typed !== "" && matching.length === 0 && (
        <p className="text-fg-muted">{t("browse-tags-none", { text: text.trim() })}</p>
      )}
    </>
  );
}

function yearSpanLabel(t: Translate, span: YearSpan): string {
  if (span.from !== null && span.from === span.to) return t("browse-years-this");
  return yearsLabel(t, span.from, span.to);
}

/**
 * Every filter of Steam's search that Patina knows. Only buttons, checkboxes
 * and one text field, so all of it works with a controller. `hasSort` where
 * there is no menu for it beside the title.
 */
export function StoreFilters({
  query,
  change,
  currency,
  hasSort,
}: {
  query: StoreQuery;
  change: ChangeFilters;
  currency: string;
  hasSort: boolean;
}) {
  const { locale, t } = useI18n();
  return (
    <div className="flex flex-col gap-6">
      {hasSort && (
        <FilterGroup title={t("sort-label")}>
          <div className={CHOICES}>
            {STORE_SORTS.map((sort) => (
              <Choice key={sort} isOn={query.sort === sort} onPress={() => change({ sort })}>
                {t(`browse-sort-${sort}`)}
              </Choice>
            ))}
          </div>
        </FilterGroup>
      )}
      <FilterGroup title={t("browse-price")}>
        <div className={CHOICES}>
          {PRICE_STEPS_CENTS.map((cents) => {
            const isOn = query.max_price_cents === cents;
            return (
              <Choice
                key={cents}
                isOn={isOn}
                onPress={() => change({ max_price_cents: isOn ? null : cents })}
              >
                {priceLabel(t, locale, cents, currency)}
              </Choice>
            );
          })}
        </div>
        <Checkbox
          label={t("browse-on-sale")}
          checked={query.is_on_sale}
          onChange={(is_on_sale) => change({ is_on_sale })}
        />
      </FilterGroup>
      <FilterGroup title={t("browse-discount")}>
        <div className={CHOICES}>
          {DISCOUNT_STEPS.map((percent) => {
            const isOn = query.min_discount === percent;
            return (
              <Choice
                key={percent}
                isOn={isOn}
                onPress={() => change({ min_discount: isOn ? null : percent })}
              >
                {t("browse-discount-step", { percent })}
              </Choice>
            );
          })}
        </div>
      </FilterGroup>
      <FilterGroup title={t("browse-tags")}>
        <TagFilter query={query} change={change} />
      </FilterGroup>
      <FilterGroup title={t("browse-positive")}>
        <div className={CHOICES}>
          {POSITIVE_STEPS.map((percent) => {
            const isOn = query.min_positive === percent;
            return (
              <Choice
                key={percent}
                isOn={isOn}
                onPress={() => change({ min_positive: isOn ? null : percent })}
              >
                {t("browse-positive-step", { percent })}
              </Choice>
            );
          })}
        </div>
      </FilterGroup>
      <FilterGroup title={t("browse-show-only")}>
        <Checkbox
          label={t("browse-deck")}
          description={t("browse-deck-help")}
          checked={query.is_deck_ready}
          onChange={(is_deck_ready) => change({ is_deck_ready })}
        />
        <Checkbox
          label={t("browse-controller")}
          checked={query.has_controller}
          onChange={(has_controller) => change({ has_controller })}
        />
        <Checkbox
          label={t("browse-hide-owned")}
          checked={query.ownership === "not_owned"}
          onChange={(isHidden) => change({ ownership: isHidden ? "not_owned" : "all" })}
        />
        <Checkbox
          label={t("browse-hide-ai")}
          checked={query.hides_ai}
          onChange={(hides_ai) => change({ hides_ai })}
        />
      </FilterGroup>
      <FilterGroup title={t("browse-players")}>
        <div className={CHOICES}>
          {STORE_PLAY_MODES.map((mode) => {
            const isOn = query.players.includes(mode);
            return (
              <Choice
                key={mode}
                isOn={isOn}
                onPress={() =>
                  change({
                    players: isOn
                      ? query.players.filter((other) => other !== mode)
                      : [...query.players, mode],
                  })
                }
              >
                {t(`play-mode-${mode}`)}
              </Choice>
            );
          })}
        </div>
      </FilterGroup>
      <FilterGroup title={t("browse-years")}>
        <div className={CHOICES}>
          {yearSpans().map((span) => {
            const isOn = query.min_year === span.from && query.max_year === span.to;
            return (
              <Choice
                key={`${span.from}-${span.to}`}
                isOn={isOn}
                onPress={() =>
                  change(
                    isOn
                      ? { min_year: null, max_year: null }
                      : { min_year: span.from, max_year: span.to },
                  )
                }
              >
                {yearSpanLabel(t, span)}
              </Choice>
            );
          })}
        </div>
      </FilterGroup>
    </div>
  );
}
