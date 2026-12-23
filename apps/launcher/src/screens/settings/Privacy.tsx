import type { PrivacySettings } from "@patina/bindings/PrivacySettings";
import type { Settings } from "@patina/bindings/Settings";
import type { Visibility } from "@patina/bindings/Visibility";
import { Button, Field, Input, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  CirclePause,
  Copy,
  EyeOff,
  Globe,
  Link,
  MessageCircle,
  RefreshCw,
} from "lucide-react";
import { useState } from "react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { formatDate } from "../../lib/format";
import { api } from "../../lib/ipc";
import { keys, useBootstrap, useDepotStatus, useUpdateSettings } from "../../lib/queries";
import { ErrorLine, Reveal, Swap } from "./motion";

const SECTIONS = ["profile", "stats", "activity", "played_together"] as const;
const VISIBILITIES: Visibility[] = ["community", "friends", "me"];

/** Who sees what on the Depot, invisible mode, and pausing play tracking. */
export function PrivacySettingsSection({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const depot = useDepotStatus();
  return (
    <div className="flex flex-col gap-10">
      <div className="flex flex-col gap-2">
        <Switch
          icon={CirclePause}
          label={t("privacy-pause-tracking")}
          description={t("privacy-pause-tracking-hint")}
          checked={settings.pause_tracking}
          onChange={(checked) => update.mutate({ ...settings, pause_tracking: checked })}
        />
        <DiscordSwitch
          settings={settings}
          onChange={(checked) => update.mutate({ ...settings, discord_presence: checked })}
        />
        <ErrorLine error={update.error} />
      </div>
      {depot.isPending ? (
        <Skeleton className="h-64" />
      ) : depot.data?.is_linked ? (
        <DepotPrivacy />
      ) : (
        <p className="text-fg-muted">{t("privacy-needs-depot")}</p>
      )}
    </div>
  );
}

function DiscordSwitch({
  settings,
  onChange,
}: {
  settings: Settings;
  onChange: (checked: boolean) => void;
}) {
  const { t } = useI18n();
  const hasDiscord = useBootstrap().data?.has_discord ?? false;
  if (!hasDiscord) return null;
  return (
    <Switch
      icon={MessageCircle}
      label={t("privacy-discord")}
      description={t("privacy-discord-hint")}
      checked={settings.discord_presence}
      onChange={onChange}
    />
  );
}

function DepotPrivacy() {
  const { t } = useI18n();
  const client = useQueryClient();
  const me = useQuery({ queryKey: keys.mySocial, queryFn: api.getMySocialProfile });
  const save = useMutation({
    mutationFn: (privacy: PrivacySettings) => api.updatePrivacy(privacy),
    onSuccess: () => client.invalidateQueries({ queryKey: ["social"] }),
  });
  if (me.isPending) return <Skeleton className="h-64" />;
  if (me.isLoadingError) return <QueryError error={me.error} onRetry={() => void me.refetch()} />;
  const privacy = me.data.privacy;
  const change = (patch: Partial<PrivacySettings>) => save.mutate({ ...privacy, ...patch });
  const options = VISIBILITIES.map((value) => ({
    value,
    label: t(`privacy-visibility-${value}`),
  }));
  return (
    <section aria-labelledby="privacy-depot" className="flex flex-col gap-6">
      <div className="flex flex-col gap-1">
        <h3 id="privacy-depot" className="font-semibold text-fg">
          {t("privacy-depot")}
        </h3>
        <p className="text-fg-muted">{t("privacy-depot-hint")}</p>
      </div>
      {SECTIONS.map((section) => (
        <Field
          key={section}
          label={t(`privacy-section-${section}`)}
          description={t(`privacy-section-${section}-hint`)}
        >
          {(id) => (
            <Select
              id={id}
              value={privacy[section]}
              onChange={(value) => change({ [section]: value as Visibility })}
              options={options}
            />
          )}
        </Field>
      ))}
      <Switch
        icon={EyeOff}
        label={t("privacy-invisible")}
        description={t("privacy-invisible-hint")}
        checked={privacy.is_invisible}
        onChange={(checked) => change({ is_invisible: checked })}
      />
      <p className="text-fg-muted">
        {t("privacy-hidden-games", { count: me.data.hidden_games.length })}
      </p>
      <PublicPage />
      <ErrorLine error={save.error} />
    </section>
  );
}

/** The read-only page shared by a secret link. The Depot shows the link once. */
function PublicPage() {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const status = useQuery({ queryKey: keys.publicLink, queryFn: api.getPublicLink });
  const [link, setLink] = useState<string | null>(null);
  const [isCopied, setIsCopied] = useState(false);
  const refresh = () => client.invalidateQueries({ queryKey: keys.publicLink });
  const create = useMutation({
    mutationFn: api.createPublicLink,
    onSuccess: (url) => {
      setLink(url);
      setIsCopied(false);
      return refresh();
    },
  });
  const turnOff = useMutation({
    mutationFn: api.deletePublicLink,
    onSuccess: () => {
      setLink(null);
      return refresh();
    },
  });
  const copy = useMutation({
    mutationFn: (url: string) => navigator.clipboard.writeText(url),
    onSuccess: () => setIsCopied(true),
  });
  const error = create.error ?? turnOff.error ?? copy.error;
  return (
    <section aria-labelledby="privacy-public" className="flex flex-col gap-3">
      <div className="flex flex-col gap-1">
        <h3 id="privacy-public" className="font-semibold text-fg">
          {t("privacy-public-page")}
        </h3>
        <p className="max-w-prose text-fg-muted">{t("privacy-public-page-hint")}</p>
      </div>
      {status.isPending && <Skeleton className="h-10" />}
      {status.isLoadingError && (
        <QueryError error={status.error} onRetry={() => void status.refetch()} />
      )}
      {status.data && (
        <Switch
          icon={Globe}
          label={t("privacy-public-page-on")}
          checked={status.data.is_on}
          disabled={create.isPending || turnOff.isPending}
          onChange={(checked) => (checked ? create.mutate() : turnOff.mutate())}
        />
      )}
      <Reveal when={link !== null} className="flex flex-col gap-2">
        {link && (
          <>
            <Field
              icon={Link}
              label={t("privacy-public-link")}
              description={t("privacy-public-link-once")}
            >
              {(id) => (
                <Input id={id} readOnly value={link} onFocus={(event) => event.target.select()} />
              )}
            </Field>
            <Button
              variant="secondary"
              icon={isCopied ? Check : Copy}
              className="self-start"
              onClick={() => copy.mutate(link)}
            >
              <Swap id={isCopied ? "copied" : "copy"} arrival="fade-in">
                {isCopied ? t("action-copied") : t("action-copy-link")}
              </Swap>
            </Button>
          </>
        )}
      </Reveal>
      <Reveal
        when={status.data?.is_on === true && !link && !turnOff.isPending}
        className="flex flex-col gap-2"
      >
        <p className="text-fg-muted">
          {t("privacy-public-link-hidden", {
            date: formatDate(locale, status.data?.created_at ?? 0),
          })}
        </p>
        <Button
          variant="secondary"
          icon={RefreshCw}
          className="self-start"
          isLoading={create.isPending}
          onClick={() => create.mutate()}
        >
          {t("action-new-link")}
        </Button>
      </Reveal>
      <ErrorLine error={error} />
    </section>
  );
}
