import type { PrivacySettings } from "@patina/bindings/PrivacySettings";
import type { Settings } from "@patina/bindings/Settings";
import type { Visibility } from "@patina/bindings/Visibility";
import { Field, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys, useBootstrap, useDepotStatus, useUpdateSettings } from "../../lib/queries";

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
          label={t("privacy-pause-tracking")}
          description={t("privacy-pause-tracking-hint")}
          checked={settings.pause_tracking}
          onChange={(checked) => update.mutate({ ...settings, pause_tracking: checked })}
        />
        <DiscordSwitch
          settings={settings}
          onChange={(checked) => update.mutate({ ...settings, discord_presence: checked })}
        />
        {update.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, update.error)}
          </p>
        )}
      </div>
      {depot.data?.is_linked ? (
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
  if (me.isError) return <QueryError error={me.error} onRetry={() => void me.refetch()} />;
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
        label={t("privacy-invisible")}
        description={t("privacy-invisible-hint")}
        checked={privacy.is_invisible}
        onChange={(checked) => change({ is_invisible: checked })}
      />
      <p className="text-fg-muted">
        {t("privacy-hidden-games", { count: me.data.hidden_games.length })}
      </p>
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </section>
  );
}
