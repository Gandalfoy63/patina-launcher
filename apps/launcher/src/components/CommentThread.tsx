import type { Comment } from "@patina/bindings/Comment";
import type { PersonRef } from "@patina/bindings/PersonRef";
import { Button, glideList, IconButton, Skeleton, Textarea } from "@patina/ui";
import { type QueryKey, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Send, Trash2 } from "lucide-react";
import { useId, useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { describeError, QueryError } from "./ErrorMessage";

const MAX_COMMENT_CHARACTERS = 500;

export function PersonLink({ person }: { person: PersonRef }) {
  return (
    <Link
      to={`/people/${person.id}`}
      className="rounded-sm font-semibold text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
    >
      {person.display_name}
    </Link>
  );
}

/** Where a thread's comments come from and go. */
export type CommentSource = {
  queryKey: QueryKey;
  /** Refreshed after a change, such as counts shown elsewhere. */
  invalidateKey: QueryKey;
  load: () => Promise<Comment[]>;
  add: (body: string) => Promise<void>;
  remove: (commentId: number) => Promise<void>;
};

function CommentRow({ comment, source }: { comment: Comment; source: CommentSource }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const remove = useMutation({
    mutationFn: () => source.remove(comment.id),
    onSuccess: () => client.invalidateQueries({ queryKey: source.invalidateKey }),
  });
  return (
    <li className="flex items-start gap-3">
      <div className="min-w-0 flex-1">
        <p className="text-sm">
          <PersonLink person={comment.author} />{" "}
          <span className="text-fg-subtle">{formatRelativeTime(locale, comment.created_at)}</span>
        </p>
        <p className="whitespace-pre-line text-fg">{comment.body}</p>
        {remove.isError && (
          <p role="alert" className="reveal-in text-danger text-sm">
            {describeError(t, remove.error)}
          </p>
        )}
      </div>
      {comment.can_delete && (
        <IconButton
          icon={Trash2}
          label={t("feed-delete-comment")}
          size="sm"
          onClick={() => remove.mutate()}
          disabled={remove.isPending}
        />
      )}
    </li>
  );
}

/** A list of comments with a box to add one. */
export function CommentThread({ source }: { source: CommentSource }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const inputId = useId();
  const [draft, setDraft] = useState("");
  const comments = useQuery({
    queryKey: source.queryKey,
    queryFn: source.load,
  });
  const add = useMutation({
    mutationFn: () => source.add(draft),
    onSuccess: () => {
      setDraft("");
      return client.invalidateQueries({ queryKey: source.invalidateKey });
    },
  });
  return (
    <div className="flex flex-col gap-3 border-border border-t pt-3">
      {comments.isPending && <Skeleton className="h-10" />}
      {comments.isLoadingError && (
        <QueryError error={comments.error} onRetry={() => void comments.refetch()} />
      )}
      {comments.data && comments.data.length === 0 && (
        <p className="text-fg-muted text-sm">{t("feed-no-comments")}</p>
      )}
      {comments.data && comments.data.length > 0 && (
        <ul ref={glideList} className="fade-in flex flex-col gap-3">
          {comments.data.map((comment) => (
            <CommentRow key={comment.id} comment={comment} source={source} />
          ))}
        </ul>
      )}
      <form
        className="flex items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (draft.trim()) add.mutate();
        }}
      >
        <label htmlFor={inputId} className="sr-only">
          {t("feed-comment")}
        </label>
        <Textarea
          id={inputId}
          rows={1}
          value={draft}
          maxLength={MAX_COMMENT_CHARACTERS}
          placeholder={t("feed-comment-placeholder")}
          onChange={(event) => setDraft(event.target.value)}
        />
        <Button
          type="submit"
          icon={Send}
          isLoading={add.isPending}
          disabled={!draft.trim()}
          variant="secondary"
        >
          {t("feed-send")}
        </Button>
      </form>
      {add.isError && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, add.error)}
        </p>
      )}
    </div>
  );
}
