import type { Bootstrap } from "@patina/bindings/Bootstrap";
import { Button, cx, isMotionReduced, Switch } from "@patina/ui";
import { useMutation } from "@tanstack/react-query";
import {
  Check,
  Clapperboard,
  Copy,
  Download,
  FlaskConical,
  type LucideIcon,
  RotateCcw,
  X,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import { createPortal } from "react-dom";
import { ControllerTest } from "../../components/ControllerTest";
import { useI18n } from "../../i18n/I18nProvider";
import { LaunchPreview } from "../../launch/LaunchOverlay";
import { useUpdateSettings } from "../../lib/queries";
import { TEST_ITEMS, type TestResult, useTestResults } from "../../lib/testChecklist";
import { UpdatePreview } from "../../shell/UpdatePrompt";
import { ErrorLine } from "./motion";

type Preview = "launch" | "update";

/** Unlocked by pressing the logo in About: replays, a controller test and what still needs testing. */
export function Developer({ bootstrap }: { bootstrap: Bootstrap }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const { settings } = bootstrap;
  const [preview, setPreview] = useState<Preview | null>(null);
  const isReduced = settings.reduce_motion || isMotionReduced();

  return (
    <div className="flex flex-col gap-10">
      <Switch
        icon={FlaskConical}
        label={t("developer-show")}
        description={t("developer-show-help")}
        checked={settings.developer_options}
        onChange={(checked) => update.mutate({ ...settings, developer_options: checked })}
      />
      <Checklist bootstrap={bootstrap} />
      <Section title={t("developer-replay")}>
        <Replay
          icon={RotateCcw}
          label={t("settings-replay-onboarding")}
          help={t("settings-replay-onboarding-help")}
          isLoading={update.isPending}
          onClick={() => update.mutate({ ...settings, is_onboarded: false })}
        />
        <Replay
          icon={Clapperboard}
          label={t("developer-replay-launch")}
          help={t(isReduced ? "developer-replay-launch-reduced" : "developer-replay-launch-help")}
          isDisabled={isReduced}
          onClick={() => setPreview("launch")}
        />
        <Replay
          icon={Download}
          label={t("developer-replay-update")}
          help={t("developer-replay-update-help")}
          onClick={() => setPreview("update")}
        />
        <ErrorLine error={update.error} />
      </Section>
      <Section title={t("controller-test-title")} help={t("controller-test-help")}>
        <ControllerTest />
      </Section>
      {/* On the body: a fixed layer inside the scrolling page would only cover the page. */}
      {preview === "launch" &&
        createPortal(<LaunchPreview onDone={() => setPreview(null)} />, document.body)}
      {preview === "update" && (
        <UpdatePreview version={bootstrap.version} onDone={() => setPreview(null)} />
      )}
    </div>
  );
}

function Section({ title, help, children }: { title: string; help?: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <h3 className="font-semibold text-fg text-lg">{title}</h3>
        {help && <p className="text-fg-muted">{help}</p>}
      </div>
      {children}
    </section>
  );
}

function Replay({
  icon,
  label,
  help,
  isLoading,
  isDisabled,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  help: string;
  isLoading?: boolean;
  isDisabled?: boolean;
  onClick: () => void;
}) {
  return (
    <div className="flex flex-col items-start gap-2">
      <Button
        variant="secondary"
        icon={icon}
        isLoading={isLoading}
        disabled={isDisabled}
        onClick={onClick}
      >
        {label}
      </Button>
      <p className="text-fg-subtle text-sm">{help}</p>
    </div>
  );
}

const ANSWERS: { result: TestResult; label: string; icon: LucideIcon }[] = [
  { result: "works", label: "test-works", icon: Check },
  { result: "broken", label: "test-broken", icon: X },
];

/** What needs a person: each item takes an answer, kept on this computer. */
function Checklist({ bootstrap }: { bootstrap: Bootstrap }) {
  const { t } = useI18n();
  const { results, answer } = useTestResults();
  const items = TEST_ITEMS.filter(
    (item) => !("platform" in item) || item.platform === bootstrap.platform,
  );
  const answered = items.filter(({ id }) => results[id]).length;
  const copy = useMutation({
    mutationFn: () => {
      const lines = items.map(({ id }) => {
        const result = results[id];
        return `- ${t(`test-${id}`)}: ${t(result ? `test-${result}` : "test-not-tested")}`;
      });
      const title = `Patina ${bootstrap.version}, ${bootstrap.platform}`;
      return navigator.clipboard.writeText([title, "", ...lines].join("\n"));
    },
  });

  return (
    <Section title={t("test-title")} help={t("test-help")}>
      <ul className="flex flex-col divide-y divide-border rounded-lg border border-border bg-surface">
        {items.map(({ id }) => (
          <li key={id} className="flex items-center gap-4 p-4">
            <div className="min-w-0 flex-1">
              <p id={`test-${id}`} className="text-fg">
                {t(`test-${id}`)}
              </p>
              <p className="text-fg-muted text-sm">{t(`test-${id}-how`)}</p>
            </div>
            <fieldset aria-labelledby={`test-${id}`} className="flex shrink-0 gap-2 border-0 p-0">
              {ANSWERS.map(({ result, label, icon }) => {
                const isGiven = results[id] === result;
                return (
                  <Button
                    key={result}
                    size="sm"
                    variant={!isGiven ? "ghost" : result === "broken" ? "danger" : "secondary"}
                    icon={icon}
                    aria-pressed={isGiven}
                    className={cx(isGiven && result === "works" && "text-success!")}
                    onClick={() => {
                      answer(id, result);
                      // The copied report no longer matches.
                      copy.reset();
                    }}
                  >
                    {t(label)}
                  </Button>
                );
              })}
            </fieldset>
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap items-center gap-4">
        <Button variant="secondary" icon={Copy} onClick={() => copy.mutate()}>
          {t("test-copy")}
        </Button>
        <p role="status" className="text-fg-muted">
          {copy.isSuccess
            ? t("test-copied")
            : t("test-progress", { done: answered, total: items.length })}
        </p>
      </div>
      <ErrorLine error={copy.error} />
    </Section>
  );
}
