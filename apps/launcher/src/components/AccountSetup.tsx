import type { Accounts } from "@patina/bindings/Accounts";
import { Badge, Button, buttonClasses, Field, Input, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleCheck,
  KeyRound,
  LogIn,
  LogOut,
  type LucideIcon,
  Server,
  Trophy,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import { Link } from "react-router";
import { useI18n, useT } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys, useBootstrap, useUpdateSettings } from "../lib/queries";
import { StoreIcon } from "./BrandIcon";
import { describeError, QueryError } from "./ErrorMessage";

const DEPOT_SETTINGS_PATH = "/settings?tab=depot";
const METADATA_SETTINGS_PATH = "/settings?tab=metadata";

const useAccounts = () => useQuery({ queryKey: keys.accounts, queryFn: api.getAccounts });

/** Runs an account change, then shows what it unlocked: achievements and games. */
function useAccountChange<Input>(change: (input: Input) => Promise<Accounts>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: change,
    onSuccess: (accounts) => {
      client.setQueryData(keys.accounts, accounts);
      void client.invalidateQueries({ queryKey: keys.secrets });
      void client.invalidateQueries({ queryKey: ["game-achievements"] });
    },
  });
}

const hasSteam = (accounts: Accounts) =>
  accounts.can_read_steam && (accounts.steam !== null || accounts.is_steam_app_signed_in);
const hasRetro = (accounts: Accounts) =>
  accounts.can_read_retroachievements && accounts.retroachievements_user !== null;

/** Home's optional setup: gone once everything works, or when hidden. */
export function HomeAccountSetup() {
  const t = useT();
  const settings = useBootstrap().data?.settings;
  const update = useUpdateSettings();
  const accounts = useAccounts();
  // A bonus on Home: nothing to load or report there, Settings has it all.
  if (!settings || settings.is_account_setup_hidden || !accounts.data) return null;
  const { data } = accounts;
  if (data.is_depot_linked && hasSteam(data) && hasRetro(data)) return null;
  return (
    <section
      aria-labelledby="account-setup"
      className="fade-in flex flex-col gap-3 rounded-lg border border-border bg-surface/80 p-4"
    >
      <header className="flex items-center gap-2">
        <div className="flex-1">
          <h2 id="account-setup" className="font-semibold text-fg">
            {t("accounts-title")}
          </h2>
          <p className="text-fg-muted text-sm">{t("accounts-home-hint")}</p>
        </div>
        <Button
          size="sm"
          variant="ghost"
          isLoading={update.isPending}
          onClick={() => update.mutate({ ...settings, is_account_setup_hidden: true })}
        >
          {t("accounts-hide")}
        </Button>
      </header>
      <AccountRows accounts={data} />
      {update.isError && (
        <p role="alert" className="text-danger text-sm">
          {describeError(t, update.error)}
        </p>
      )}
    </section>
  );
}

/** The same rows in Settings, always there. */
export function AccountSettings() {
  const t = useT();
  const accounts = useAccounts();
  return (
    <section aria-labelledby="account-settings" className="flex flex-col gap-3">
      <h3 id="account-settings" className="font-semibold text-fg">
        {t("accounts-title")}
      </h3>
      {accounts.isPending && <Skeleton className="h-48" />}
      {accounts.isLoadingError && (
        <QueryError error={accounts.error} onRetry={() => void accounts.refetch()} />
      )}
      {accounts.data && <AccountRows accounts={accounts.data} />}
    </section>
  );
}

function AccountRows({ accounts }: { accounts: Accounts }) {
  return (
    <ul className="flex flex-col divide-y divide-border">
      <DepotRow accounts={accounts} />
      <SteamRow accounts={accounts} />
      <RetroRow accounts={accounts} />
    </ul>
  );
}

function Row({
  icon,
  title,
  hint,
  isReady,
  error,
  children,
}: {
  icon: ReactNode;
  title: string;
  hint: string;
  isReady: boolean;
  error?: unknown;
  children?: ReactNode;
}) {
  const t = useT();
  return (
    <li className="flex flex-col gap-2 py-3">
      <div className="flex flex-wrap items-center gap-3">
        <span className="flex size-9 shrink-0 items-center justify-center rounded-sm bg-surface-raised text-fg-muted">
          {icon}
        </span>
        <div className="flex min-w-48 flex-1 flex-col">
          <span className="font-medium text-fg">{title}</span>
          <span className="text-fg-muted text-sm">{hint}</span>
        </div>
        {isReady && (
          <Badge tone="success" icon={CircleCheck}>
            {t("accounts-ready")}
          </Badge>
        )}
        {children}
      </div>
      {error != null && (
        <p role="alert" className="text-danger text-sm">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}

const rowIcon = (Icon: LucideIcon) => <Icon aria-hidden size={18} />;

/** The account is known but nothing may read it yet. */
function AddKeyLink() {
  const t = useT();
  return (
    <Link to={METADATA_SETTINGS_PATH} className={buttonClasses("ghost", "sm")}>
      <KeyRound aria-hidden size={16} />
      {t("accounts-add-key")}
    </Link>
  );
}

function DepotRow({ accounts }: { accounts: Accounts }) {
  const { t, locale } = useI18n();
  const services = [
    accounts.depot.igdb && "IGDB",
    accounts.depot.steamgriddb && "SteamGridDB",
    accounts.depot.steam && "Steam",
    accounts.depot.retroachievements && "RetroAchievements",
    accounts.depot.modio && "mod.io",
  ].filter((name) => name !== false);
  const hint = !accounts.is_depot_linked
    ? t("accounts-depot-hint")
    : services.length === 0
      ? t("accounts-depot-no-keys")
      : t("accounts-depot-services", {
          services: new Intl.ListFormat(locale, { type: "conjunction" }).format(services),
        });
  return (
    <Row
      icon={rowIcon(Server)}
      title="Patina Depot"
      hint={hint}
      isReady={accounts.is_depot_linked && services.length > 0}
    >
      {!accounts.is_depot_linked && (
        <Link to={DEPOT_SETTINGS_PATH} className={buttonClasses("secondary", "sm")}>
          {t("home-link-depot")}
        </Link>
      )}
    </Row>
  );
}

function SteamRow({ accounts }: { accounts: Accounts }) {
  const t = useT();
  const signIn = useAccountChange(() => api.steamSignIn());
  const signOut = useAccountChange(() => api.steamSignOut());
  const { steam } = accounts;
  const isKnown = steam !== null || accounts.is_steam_app_signed_in;
  const hint = signIn.isPending
    ? t("accounts-steam-waiting")
    : isKnown && !accounts.can_read_steam
      ? t("accounts-steam-needs-key")
      : steam
        ? t("accounts-signed-in-as", { name: steam.name ?? steam.steam_id })
        : accounts.is_steam_app_signed_in
          ? t("accounts-steam-app")
          : t("accounts-steam-hint");
  return (
    <Row
      icon={<StoreIcon store="steam" size={18} />}
      title="Steam"
      hint={hint}
      isReady={hasSteam(accounts)}
      error={signIn.error ?? signOut.error}
    >
      {isKnown && !accounts.can_read_steam && <AddKeyLink />}
      {steam ? (
        <Button
          size="sm"
          variant="ghost"
          icon={LogOut}
          isLoading={signOut.isPending}
          onClick={() => signOut.mutate(undefined)}
        >
          {t("nexus-sign-out")}
        </Button>
      ) : (
        <Button
          size="sm"
          variant="secondary"
          icon={LogIn}
          isLoading={signIn.isPending}
          onClick={() => signIn.mutate(undefined)}
        >
          {t("accounts-steam-sign-in")}
        </Button>
      )}
    </Row>
  );
}

function RetroRow({ accounts }: { accounts: Accounts }) {
  const t = useT();
  const [name, setName] = useState("");
  const save = useAccountChange(api.setRetroAchievementsUser);
  const remove = useAccountChange(() => api.removeRetroAchievementsUser());
  const user = accounts.retroachievements_user;
  const hint = !user
    ? t("accounts-retro-hint")
    : accounts.can_read_retroachievements
      ? t("accounts-signed-in-as", { name: user })
      : t("accounts-retro-needs-key", { name: user });
  return (
    <Row
      icon={rowIcon(Trophy)}
      title="RetroAchievements"
      hint={hint}
      isReady={hasRetro(accounts)}
      error={save.error ?? remove.error}
    >
      {user ? (
        <>
          {!accounts.can_read_retroachievements && <AddKeyLink />}
          <Button
            size="sm"
            variant="ghost"
            isLoading={remove.isPending}
            onClick={() => remove.mutate(undefined)}
          >
            {t("action-remove")}
          </Button>
        </>
      ) : (
        <form
          className="flex items-end gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (name.trim()) save.mutate(name.trim(), { onSuccess: () => setName("") });
          }}
        >
          <Field label={t("metadata-username")}>
            {(id) => (
              <Input
                id={id}
                value={name}
                autoComplete="off"
                spellCheck={false}
                maxLength={64}
                className="w-44"
                onChange={(event) => setName(event.target.value)}
              />
            )}
          </Field>
          <Button
            type="submit"
            variant="secondary"
            isLoading={save.isPending}
            disabled={!name.trim()}
          >
            {t("action-save")}
          </Button>
        </form>
      )}
    </Row>
  );
}
