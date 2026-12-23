import type { GameDetail } from "@patina/bindings/GameDetail";
import { Badge, buttonClasses, cx, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, Settings as SettingsIcon } from "lucide-react";
import { Link } from "react-router";
import { QueryError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

export const EMULATOR_SETTINGS_PATH = "/settings?tab=emulators";

/** What an emulated game needs before it starts: its emulator and system files. */
export function GameDependencies({ game }: { game: GameDetail }) {
  const { t } = useI18n();
  const emulators = useQuery({ queryKey: keys.emulators, queryFn: api.listEmulators });
  if (emulators.isPending) return <Skeleton className="h-24" />;
  if (emulators.isLoadingError) {
    return <QueryError error={emulators.error} onRetry={() => void emulators.refetch()} />;
  }
  const platform = emulators.data.find((entry) => entry.platform === game.summary.platform);
  if (!platform) {
    return <p className="text-fg-muted">{t("dependencies-unsupported")}</p>;
  }
  const emulatorId = game.launch_options.emulator_id ?? platform.selected_id;
  const emulator = platform.emulators.find((entry) => entry.id === emulatorId);
  if (!emulator) return null;
  const isUsable = emulator.installed_version !== null || emulator.system_program !== null;
  const checksFiles = emulator.installed_version !== null;

  return (
    <div className="flex flex-col gap-3">
      <ul className="flex flex-col gap-2">
        <DependencyRow
          label={emulator.name}
          isReady={isUsable}
          readyLabel={
            emulator.installed_version
              ? t("emulator-installed", { version: emulator.installed_version })
              : t("emulator-system-copy")
          }
          missingLabel={t("emulator-not-installed")}
        />
        {checksFiles &&
          emulator.system_files.map((file) => (
            <DependencyRow
              key={file.kind}
              label={t(`system-file-${file.kind}`)}
              isReady={file.is_present}
              readyLabel={t("system-file-present")}
              missingLabel={t("system-file-missing")}
            />
          ))}
      </ul>
      <Link
        to={EMULATOR_SETTINGS_PATH}
        className={cx(buttonClasses("secondary", "sm"), "self-start")}
      >
        <SettingsIcon aria-hidden size={16} />
        {t("action-open-emulator-settings")}
      </Link>
    </div>
  );
}

function DependencyRow({
  label,
  isReady,
  readyLabel,
  missingLabel,
}: {
  label: string;
  isReady: boolean;
  readyLabel: string;
  missingLabel: string;
}) {
  return (
    <li className="flex items-center justify-between gap-3 rounded-md border border-border bg-surface p-3">
      <span className="truncate text-fg">{label}</span>
      {isReady ? (
        <Badge tone="success" icon={CircleCheck} className="land-in">
          {readyLabel}
        </Badge>
      ) : (
        <Badge tone="warning" icon={CircleAlert}>
          {missingLabel}
        </Badge>
      )}
    </li>
  );
}
