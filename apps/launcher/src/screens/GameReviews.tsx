import type { GameSummary } from "@patina/bindings/GameSummary";
import type { Review } from "@patina/bindings/Review";
import { Button, cx, glideList, Skeleton, Textarea } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Save, ThumbsDown, ThumbsUp, Trash2 } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { Link } from "react-router";
import { describeError, QueryError } from "../components/ErrorMessage";
import { PressButton } from "../components/PressButton";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

const MAX_REVIEW_CHARACTERS = 4000;

function Thumb({ isPositive }: { isPositive: boolean }) {
  const { t } = useI18n();
  const Icon = isPositive ? ThumbsUp : ThumbsDown;
  return (
    <span className={cx("flex items-center gap-1", isPositive ? "text-success" : "text-danger")}>
      <Icon aria-hidden size={16} />
      <span className="text-sm">{isPositive ? t("review-positive") : t("review-negative")}</span>
    </span>
  );
}

function MyReview({ game, mine }: { game: GameSummary; mine: Review | null }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const bodyId = useId();
  const [isPositive, setIsPositive] = useState<boolean | null>(mine?.is_positive ?? null);
  const [body, setBody] = useState(mine?.body ?? "");
  useEffect(() => {
    setIsPositive(mine?.is_positive ?? null);
    setBody(mine?.body ?? "");
  }, [mine]);
  const refresh = () => client.invalidateQueries({ queryKey: keys.reviews(game.game_key) });
  const save = useMutation({
    mutationFn: (positive: boolean) =>
      api.saveReview({
        game: { game_key: game.game_key, title: game.title, platform: game.platform },
        is_positive: positive,
        body,
      }),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: () => api.deleteReview(game.game_key),
    onSuccess: refresh,
  });
  const error = save.error ?? remove.error;
  return (
    <form
      className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (isPositive !== null) save.mutate(isPositive);
      }}
    >
      <fieldset className="flex flex-wrap items-center gap-2">
        <legend className="mb-2 font-semibold">{mine ? t("review-yours") : t("review-ask")}</legend>
        <PressButton
          icon={ThumbsUp}
          isPressed={isPositive === true}
          className={cx(isPositive === true && "text-success")}
          onClick={() => setIsPositive(true)}
        >
          {t("review-recommend")}
        </PressButton>
        <PressButton
          icon={ThumbsDown}
          isPressed={isPositive === false}
          className={cx(isPositive === false && "text-danger")}
          onClick={() => setIsPositive(false)}
        >
          {t("review-not-recommend")}
        </PressButton>
      </fieldset>
      <label htmlFor={bodyId} className="sr-only">
        {t("review-text")}
      </label>
      <Textarea
        id={bodyId}
        value={body}
        maxLength={MAX_REVIEW_CHARACTERS}
        placeholder={t("review-placeholder")}
        onChange={(event) => setBody(event.target.value)}
      />
      <div className="flex flex-wrap gap-2">
        <Button type="submit" icon={Save} isLoading={save.isPending} disabled={isPositive === null}>
          {t("review-save")}
        </Button>
        {mine && (
          <Button
            variant="ghost"
            icon={Trash2}
            isLoading={remove.isPending}
            onClick={() => remove.mutate()}
          >
            {t("review-delete")}
          </Button>
        )}
      </div>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </form>
  );
}

/** Thumbs up or down from people on the Depot, and the viewer's own. */
export function GameReviews({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const reviews = useQuery({
    queryKey: keys.reviews(game.game_key),
    queryFn: () => api.getReviews(game.game_key),
  });
  if (reviews.isPending) return <Skeleton className="h-40" />;
  if (reviews.isLoadingError) {
    return <QueryError error={reviews.error} onRetry={() => void reviews.refetch()} />;
  }
  const { positive, negative, mine } = reviews.data;
  return (
    <div className="flex flex-col gap-4">
      <p className="text-fg-muted">
        {positive + negative === 0 ? t("review-none") : t("review-summary", { positive, negative })}
      </p>
      <MyReview game={game} mine={mine} />
      {reviews.data.reviews.length > 0 && (
        <ul ref={glideList} className="flex flex-col divide-y divide-border">
          {reviews.data.reviews.map((review) => (
            <li key={review.author.id} className="flex flex-col gap-1 py-3">
              <p className="flex flex-wrap items-center gap-3">
                <Link
                  to={`/people/${review.author.id}`}
                  className="rounded-sm font-semibold text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
                >
                  {review.author.display_name}
                </Link>
                <Thumb isPositive={review.is_positive} />
                <span className="text-fg-subtle text-sm">
                  {formatRelativeTime(locale, review.updated_at)}
                </span>
              </p>
              {review.body && <p className="whitespace-pre-line text-fg">{review.body}</p>}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
