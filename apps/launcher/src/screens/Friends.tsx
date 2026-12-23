import type { MyProfile } from "@patina/bindings/MyProfile";
import type { Person } from "@patina/bindings/Person";
import {
  Badge,
  Button,
  EmptyState,
  Field,
  glideList,
  glideSections,
  Input,
  Skeleton,
  Tabs,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Inbox, Save, Users } from "lucide-react";
import { useState } from "react";
import { useSearchParams } from "react-router";
import { ChallengeList } from "../components/Challenges";
import { describeError, QueryError } from "../components/ErrorMessage";
import { ActivityFeed } from "../components/Feed";
import { PersonRow } from "../components/People";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import "../components/social.css";

const TABS = ["activity", "friends", "requests", "community", "challenges"] as const;
type Tab = (typeof TABS)[number];
const SKELETON_ROWS = 4;

/** Friends on the Depot, friend requests, and everyone else in the community. */
export function Friends() {
  const { t } = useI18n();
  const [params, setParams] = useSearchParams();
  const requested = params.get("tab");
  const tab: Tab = (TABS as readonly string[]).includes(requested ?? "")
    ? (requested as Tab)
    : "activity";
  const people = useQuery({ queryKey: keys.people, queryFn: api.getPeople });
  const me = useQuery({ queryKey: keys.mySocial, queryFn: api.getMySocialProfile });
  const requestCount = people.data?.incoming.length ?? 0;
  const countRef = useChangeMotion<HTMLSpanElement>(requestCount, "fade");

  return (
    <div ref={glideSections} className="mx-auto flex max-w-4xl flex-col gap-8 p-8">
      <h1 className="font-semibold text-2xl text-fg">{t("friends-title")}</h1>
      {me.isPending && <Skeleton className="h-34" />}
      {me.isLoadingError && <QueryError error={me.error} onRetry={() => void me.refetch()} />}
      {me.data && <MyStatus me={me.data} />}
      <div className="flex items-center gap-3">
        <Tabs
          label={t("friends-title")}
          tabs={TABS.map((id) => ({ id, label: t(`friends-tab-${id}`) }))}
          selected={tab}
          onSelect={(id) => setParams({ tab: id }, { replace: true })}
        />
        {requestCount > 0 && (
          <Badge tone="accent" className="land-in">
            <span ref={countRef}>{t("friends-waiting", { count: requestCount })}</span>
          </Badge>
        )}
      </div>
      {tab === "challenges" && <ChallengeList />}
      {tab !== "activity" && tab !== "challenges" && people.isPending && (
        <div className="flex flex-col gap-2" aria-busy="true">
          {Array.from({ length: SKELETON_ROWS }, (_, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
            <Skeleton key={index} className="h-14" />
          ))}
        </div>
      )}
      {tab !== "activity" && tab !== "challenges" && people.isLoadingError && (
        <QueryError error={people.error} onRetry={() => void people.refetch()} />
      )}
      {tab === "activity" && <ActivityFeed />}
      {people.data && tab === "friends" && (
        <PersonList
          people={people.data.friends}
          emptyTitle={t("friends-empty-title")}
          emptyDescription={t("friends-empty-description")}
        />
      )}
      {people.data && tab === "requests" && (
        <div ref={glideSections} className="flex flex-col gap-8">
          <PersonList
            title={t("friends-incoming")}
            people={people.data.incoming}
            emptyTitle={t("friends-no-requests")}
          />
          {people.data.outgoing.length > 0 && (
            <PersonList title={t("friends-outgoing")} people={people.data.outgoing} />
          )}
        </div>
      )}
      {people.data && tab === "community" && (
        <PersonList
          people={people.data.community}
          emptyTitle={t("friends-community-empty")}
          emptyDescription={t("friends-community-empty-description")}
        />
      )}
    </div>
  );
}

function PersonList({
  title,
  people,
  emptyTitle,
  emptyDescription,
}: {
  title?: string;
  people: Person[];
  emptyTitle?: string;
  emptyDescription?: string;
}) {
  if (people.length === 0) {
    if (!emptyTitle) return null;
    return (
      <EmptyState icon={title ? Inbox : Users} title={emptyTitle} description={emptyDescription} />
    );
  }
  return (
    <section aria-label={title} className="flex flex-col gap-2">
      {title && <h2 className="font-semibold text-fg">{title}</h2>}
      <ul ref={glideList} className="flex flex-col">
        {people.map((person) => (
          <PersonRow key={person.id} person={person} />
        ))}
      </ul>
    </section>
  );
}

/** The viewer's status message, which friends see beside their name. */
function MyStatus({ me }: { me: MyProfile }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [status, setStatus] = useState(me.profile.person.status_message);
  const save = useMutation({
    mutationFn: () => api.updateSocialProfile({ status_message: status, bio: me.profile.bio }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["social"] }),
  });
  const isChanged = status.trim() !== me.profile.person.status_message;
  return (
    <section
      aria-label={t("friends-you")}
      className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4"
    >
      <p className="font-semibold text-fg">{me.profile.person.display_name}</p>
      <form
        className="flex items-end gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          save.mutate();
        }}
      >
        <div className="flex-1">
          <Field label={t("friends-status")}>
            {(id) => (
              <Input
                id={id}
                value={status}
                maxLength={120}
                placeholder={t("friends-status-placeholder")}
                onChange={(event) => setStatus(event.target.value)}
              />
            )}
          </Field>
        </div>
        <Button
          type="submit"
          variant="secondary"
          icon={Save}
          isLoading={save.isPending}
          disabled={!isChanged}
        >
          {t("action-save")}
        </Button>
      </form>
      {save.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </section>
  );
}
