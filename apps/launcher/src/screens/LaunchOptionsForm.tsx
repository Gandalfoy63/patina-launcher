import type { GameDetail } from "@patina/bindings/GameDetail";
import type { LaunchOptions } from "@patina/bindings/LaunchOptions";
import type { Runner } from "@patina/bindings/Runner";
import { Button, Field, Input, Select } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Save } from "lucide-react";
import { useState } from "react";
import { describeError } from "../components/ErrorMessage";
import { useT } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

const DEFAULT_RUNNER = "default";

function runnerValue(runner: Runner | null): string {
  if (!runner) return DEFAULT_RUNNER;
  return runner.kind === "proton" ? `proton:${runner.version}` : runner.kind;
}

function parseRunner(value: string): Runner | null {
  if (value === DEFAULT_RUNNER) return null;
  if (value.startsWith("proton:"))
    return { kind: "proton", version: value.slice("proton:".length) };
  return value === "wine" ? { kind: "wine" } : { kind: "native" };
}

function environmentText(environment: Record<string, string>): string {
  return Object.entries(environment)
    .map(([name, value]) => `${name}=${value}`)
    .join("\n");
}

function parseEnvironment(text: string): Record<string, string> {
  const environment: Record<string, string> = {};
  for (const line of text.split("\n")) {
    const separator = line.indexOf("=");
    if (separator <= 0) continue;
    environment[line.slice(0, separator).trim()] = line.slice(separator + 1).trim();
  }
  return environment;
}

/** Splits on spaces, keeping "quoted values" together. */
export function parseArguments(text: string): string[] {
  return [...text.matchAll(/"([^"]*)"|(\S+)/g)].map((match) => match[1] ?? match[2] ?? "");
}

export function argumentsText(values: string[]): string {
  return values.map((value) => (value.includes(" ") ? `"${value}"` : value)).join(" ");
}

const DEFAULT_EMULATOR = "default";

export function LaunchOptionsForm({
  game,
  isLinux,
  isEmulated,
}: {
  game: GameDetail;
  isLinux: boolean;
  isEmulated: boolean;
}) {
  const t = useT();
  const client = useQueryClient();
  const gameId = game.summary.id;
  const options = game.launch_options;
  const [argumentsValue, setArgumentsValue] = useState(argumentsText(options.arguments));
  const [environment, setEnvironment] = useState(environmentText(options.environment));
  const [runner, setRunner] = useState(runnerValue(options.runner));
  const [emulator, setEmulator] = useState(options.emulator_id ?? DEFAULT_EMULATOR);
  const showsRunner = isLinux && !isEmulated;
  const runners = useQuery({
    queryKey: keys.runners,
    queryFn: api.listRunners,
    enabled: showsRunner,
  });
  const emulators = useQuery({
    queryKey: keys.emulators,
    queryFn: api.listEmulators,
    enabled: isEmulated,
  });
  const platformEmulators =
    emulators.data?.find((entry) => entry.platform === game.summary.platform)?.emulators ?? [];

  const save = useMutation({
    mutationFn: (next: LaunchOptions) => api.saveLaunchOptions(gameId, next),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.game(gameId) }),
  });

  const submit = () =>
    save.mutate({
      ...options,
      arguments: parseArguments(argumentsValue),
      environment: parseEnvironment(environment),
      runner: parseRunner(runner),
      emulator_id: emulator === DEFAULT_EMULATOR ? null : emulator,
    });

  const runnerOptions = [
    { value: DEFAULT_RUNNER, label: t("runner-default") },
    { value: "native", label: t("runner-native") },
    ...(runners.data ?? []).map((info) => ({
      value: runnerValue(info.runner),
      label: info.runner.kind === "wine" ? t("runner-wine") : info.name,
    })),
  ];

  return (
    <form
      className="flex max-w-xl flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <Field label={t("launch-arguments")} description={t("launch-arguments-help")}>
        {(id) => (
          <Input
            id={id}
            value={argumentsValue}
            onChange={(event) => setArgumentsValue(event.target.value)}
            spellCheck={false}
          />
        )}
      </Field>
      <Field label={t("launch-environment")} description={t("launch-environment-help")}>
        {(id) => (
          <textarea
            id={id}
            rows={3}
            value={environment}
            onChange={(event) => setEnvironment(event.target.value)}
            spellCheck={false}
            className="rounded-md border border-border bg-surface-raised px-3 py-2 font-mono text-fg text-sm focus:border-focus focus:outline-none"
          />
        )}
      </Field>
      {isEmulated && platformEmulators.length > 0 && (
        <Field label={t("launch-emulator")} description={t("launch-emulator-help")}>
          {(id) => (
            <Select
              id={id}
              value={emulator}
              onChange={setEmulator}
              options={[
                { value: DEFAULT_EMULATOR, label: t("launch-emulator-default") },
                ...platformEmulators.map((entry) => ({ value: entry.id, label: entry.name })),
              ]}
            />
          )}
        </Field>
      )}
      {showsRunner && (
        <Field label={t("launch-runner")} description={t("launch-runner-help")}>
          {(id) => (
            <Select
              id={id}
              value={runner}
              onChange={(value) => setRunner(value)}
              options={runnerOptions}
            />
          )}
        </Field>
      )}
      <div className="flex items-center gap-3">
        <Button type="submit" variant="secondary" icon={Save} isLoading={save.isPending}>
          {t("action-save")}
        </Button>
        <span aria-live="polite" className={save.isError ? "text-danger" : "text-fg-muted"}>
          {(save.isError || save.isSuccess) && (
            <span key={save.submittedAt} className="reveal-in inline-block">
              {save.isError ? describeError(t, save.error) : t("saved")}
            </span>
          )}
        </span>
      </div>
    </form>
  );
}
