import type { Secret } from "@patina/bindings/Secret";
import type { SecretStatus } from "@patina/bindings/SecretStatus";
import type { Settings } from "@patina/bindings/Settings";
import { Badge, Button, Field, Input, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleAlert,
  CircleCheck,
  Database,
  ExternalLink,
  Globe,
  KeyRound,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { AccountSettings } from "../../components/AccountSetup";
import { describeError, QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys, useUpdateSettings } from "../../lib/queries";
import { ErrorLine, Reveal, Swap } from "./motion";

const STEAMGRIDDB_KEY_PAGE = "https://www.steamgriddb.com/profile/preferences/api";
const STEAM_KEY_PAGE = "https://steamcommunity.com/dev/apikey";
const RETROACHIEVEMENTS_SETTINGS_PAGE = "https://retroachievements.org/settings";
const IGDB_ACCOUNT_PAGE = "https://api-docs.igdb.com/#account-creation";
const MODIO_KEY_PAGE = "https://mod.io/me/access";

/** One per key card below, so the button under them stays put. */
const KEY_CARD_SKELETONS = ["steamgriddb", "steam", "modio", "igdb"];

/** Outside sources for details and artwork. Keys live in the system keyring. */
export function Metadata({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const status = useQuery({ queryKey: keys.secrets, queryFn: api.getSecretStatus });
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: api.getAccounts });
  const depot = accounts.data?.depot;
  const refresh = useMutation({ mutationFn: api.refreshMetadata });

  return (
    <div className="flex flex-col gap-6">
      <p className="text-fg-muted">{t("metadata-description")}</p>
      <Switch
        icon={Database}
        label={t("setting-fetch-metadata")}
        description={t("setting-fetch-metadata-help")}
        checked={settings.fetch_metadata}
        onChange={(checked) => update.mutate({ ...settings, fetch_metadata: checked })}
      />
      <PriceCountry settings={settings} />
      <ErrorLine error={update.error} />
      <AccountSettings />
      <div>
        <h3 className="font-semibold text-fg">{t("metadata-keys-title")}</h3>
        <p className="text-fg-muted text-sm">{t("metadata-keys-help")}</p>
      </div>
      {status.isPending && KEY_CARD_SKELETONS.map((key) => <Skeleton key={key} className="h-40" />)}
      {status.isLoadingError && (
        <QueryError error={status.error} onRetry={() => void status.refetch()} />
      )}
      {status.data && !status.data.is_keyring_available && (
        <p role="alert" className="flex items-center gap-2 text-warning">
          <CircleAlert aria-hidden size={16} />
          {t("error-keyring_unavailable")}
        </p>
      )}
      {status.data?.is_keyring_available && (
        <>
          <KeyCard
            title="SteamGridDB"
            description={t("metadata-steamgriddb-help")}
            link={STEAMGRIDDB_KEY_PAGE}
            isSaved={status.data.has_steamgriddb}
            isOnDepot={depot?.steamgriddb ?? false}
            fields={[{ secret: "steam_grid_db_key", label: t("metadata-api-key") }]}
          />
          <KeyCard
            title="Steam"
            description={t("metadata-steam-help")}
            link={STEAM_KEY_PAGE}
            isSaved={status.data.has_steam_web_api}
            isOnDepot={depot?.steam ?? false}
            fields={[{ secret: "steam_web_api_key", label: t("metadata-api-key") }]}
          />
          {status.data.has_retroachievements_key && (
            <KeyCard
              title="RetroAchievements"
              description={t("metadata-retroachievements-help")}
              link={RETROACHIEVEMENTS_SETTINGS_PAGE}
              isSaved={status.data.has_retroachievements_key}
              isOnDepot={depot?.retroachievements ?? false}
              fields={[{ secret: "retro_achievements_key", label: t("metadata-api-key") }]}
            />
          )}
          <KeyCard
            title="mod.io"
            description={t("metadata-modio-help")}
            link={MODIO_KEY_PAGE}
            isSaved={status.data.has_modio}
            isOnDepot={depot?.modio ?? false}
            fields={[{ secret: "modio_api_key", label: t("metadata-api-key") }]}
          />
          <KeyCard
            title="IGDB"
            description={t("metadata-igdb-help")}
            link={IGDB_ACCOUNT_PAGE}
            isSaved={status.data.has_igdb}
            isOnDepot={depot?.igdb ?? false}
            fields={[
              { secret: "igdb_client_id", label: t("metadata-client-id") },
              { secret: "igdb_client_secret", label: t("metadata-client-secret") },
            ]}
          />
        </>
      )}
      <div className="flex items-center gap-3">
        <Button
          variant="secondary"
          icon={RefreshCw}
          isLoading={refresh.isPending}
          disabled={!settings.fetch_metadata}
          onClick={() => refresh.mutate()}
        >
          {t("action-refresh-metadata")}
        </Button>
        {refresh.isSuccess && (
          <span className="reveal-in text-fg-muted">{t("metadata-refreshing")}</span>
        )}
        {refresh.isError && (
          <span role="alert" className="reveal-in text-danger">
            {describeError(t, refresh.error)}
          </span>
        )}
      </div>
    </div>
  );
}

/** Where price history comes from; the Depot's IsThereAnyDeal key fetches it. */
function PriceCountry({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const [country, setCountry] = useState(settings.price_country);
  const isValid = /^[A-Z]{2}$/.test(country);
  return (
    <form
      className="flex items-end gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (isValid) update.mutate({ ...settings, price_country: country });
      }}
    >
      <Field
        icon={Globe}
        label={t("setting-price-country")}
        description={t("setting-price-country-help")}
      >
        {(id) => (
          <Input
            id={id}
            value={country}
            maxLength={2}
            aria-invalid={!isValid}
            className="w-20 uppercase"
            onChange={(event) => setCountry(event.target.value.toUpperCase())}
          />
        )}
      </Field>
      <Button
        type="submit"
        variant="secondary"
        isLoading={update.isPending}
        disabled={!isValid || country === settings.price_country}
      >
        {t("action-save")}
      </Button>
    </form>
  );
}

type KeyField = { secret: Secret; label: string };

/** A saved key is never shown again: the card only offers to replace or remove it. */
function KeyCard({
  title,
  description,
  link,
  isSaved,
  isOnDepot,
  fields,
}: {
  title: string;
  description: string;
  link: string;
  isSaved: boolean;
  /** The linked Depot has this key: nothing to fill in here. */
  isOnDepot: boolean;
  fields: KeyField[];
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [isEditing, setIsEditing] = useState(false);
  const [values, setValues] = useState<Partial<Record<Secret, string>>>({});
  const setStatus = (status: SecretStatus) => {
    client.setQueryData(keys.secrets, status);
    void client.invalidateQueries({ queryKey: keys.accounts });
  };
  const save = useMutation({
    mutationFn: async () => {
      let status: SecretStatus | undefined;
      for (const field of fields) {
        status = await api.setSecret(field.secret, values[field.secret] ?? "");
      }
      return status;
    },
    onSuccess: (status) => {
      if (status) setStatus(status);
      setValues({});
      setIsEditing(false);
    },
  });
  const remove = useMutation({
    mutationFn: async () => {
      let status: SecretStatus | undefined;
      for (const field of fields) status = await api.removeSecret(field.secret);
      return status;
    },
    onSuccess: (status) => status && setStatus(status),
  });
  const isComplete = fields.every((field) => (values[field.secret] ?? "").trim().length > 0);
  const error = save.error ?? remove.error;

  return (
    <section className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
      <div className="flex items-center gap-3">
        <KeyRound aria-hidden size={18} className="text-fg-muted" />
        <h3 className="flex-1 font-semibold text-fg">{title}</h3>
        <Swap id={isOnDepot ? "depot" : isSaved ? "saved" : "none"}>
          {isOnDepot ? (
            <Badge tone="success" icon={CircleCheck}>
              {t("metadata-key-depot")}
            </Badge>
          ) : isSaved ? (
            <Badge tone="success" icon={CircleCheck}>
              {t("metadata-key-saved")}
            </Badge>
          ) : (
            <Badge>{t("metadata-key-none")}</Badge>
          )}
        </Swap>
      </div>
      <p className="text-fg-muted text-sm">{description}</p>
      <Reveal when={isEditing || !(isSaved || isOnDepot)} className="flex flex-col gap-3">
        {fields.map((field) => (
          <Field key={field.secret} label={field.label}>
            {(id) => (
              <Input
                id={id}
                type="password"
                autoComplete="off"
                spellCheck={false}
                value={values[field.secret] ?? ""}
                onChange={(event) =>
                  setValues((current) => ({ ...current, [field.secret]: event.target.value }))
                }
              />
            )}
          </Field>
        ))}
      </Reveal>
      <div className="flex flex-wrap items-center gap-2">
        {isEditing || !(isSaved || isOnDepot) ? (
          <>
            <Button
              size="sm"
              variant="secondary"
              isLoading={save.isPending}
              disabled={!isComplete}
              onClick={() => save.mutate()}
            >
              {t("action-save")}
            </Button>
            {isEditing && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  setValues({});
                  setIsEditing(false);
                }}
              >
                {t("action-cancel")}
              </Button>
            )}
          </>
        ) : (
          <>
            <Button size="sm" variant="secondary" onClick={() => setIsEditing(true)}>
              {isSaved ? t("action-replace") : t("metadata-use-own-key")}
            </Button>
            {isSaved && (
              <Button
                size="sm"
                variant="ghost"
                icon={Trash2}
                isLoading={remove.isPending}
                onClick={() => remove.mutate()}
              >
                {t("action-remove")}
              </Button>
            )}
          </>
        )}
        <Button
          size="sm"
          variant="ghost"
          icon={ExternalLink}
          onClick={() => void api.openLink(link)}
        >
          {t("action-get-key")}
        </Button>
      </div>
      <ErrorLine error={error} />
    </section>
  );
}
