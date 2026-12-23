import type { AppUpdateState } from "@patina/bindings/AppUpdateState";
import type { AppUpdateStatus } from "@patina/bindings/AppUpdateStatus";
import { formatBytes } from "@patina/ui";
import { type QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import type { Translate } from "../i18n/I18nProvider";
import { api } from "./ipc";

/** Matches `APP_UPDATE_EVENT` in the backend. */
const APP_UPDATE_EVENT = "app-update";
const appUpdateKey = ["app-update"] as const;

/** An answer can arrive after the event that followed it: the newer one stays. */
function keepNewest(client: QueryClient, status: AppUpdateStatus): AppUpdateStatus {
  const known = client.getQueryData<AppUpdateStatus>(appUpdateKey);
  const newest = known && known.revision > status.revision ? known : status;
  client.setQueryData(appUpdateKey, newest);
  return newest;
}

/** How Patina's own update goes. The backend owns it; events keep it fresh. */
export function useAppUpdate() {
  const client = useQueryClient();
  return useQuery({
    queryKey: appUpdateKey,
    queryFn: async () => keepNewest(client, await api.getAppUpdate()),
    staleTime: Infinity,
  });
}

/** Mounted once per shell, by the update prompt. */
export function useAppUpdateEvents() {
  const client = useQueryClient();
  useEffect(() => {
    const unlisten = listen<AppUpdateStatus>(APP_UPDATE_EVENT, (event) => {
      keepNewest(client, event.payload);
    });
    // What changed before this listener was there.
    void unlisten.then(() => client.invalidateQueries({ queryKey: appUpdateKey, exact: true }));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client]);
}

/** Looks for a newer Patina each time the settings page opens or the channel changes. */
export function useAppUpdateCheck(channel: string) {
  const client = useQueryClient();
  return useQuery({
    queryKey: [...appUpdateKey, "check", channel],
    queryFn: async () => keepNewest(client, await api.checkAppUpdate()),
    staleTime: 0,
    gcTime: 0,
  });
}

/** Runs one of the update's commands; each answers with the new status. */
export function useAppUpdateAction(action: () => Promise<AppUpdateStatus>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: action,
    onSuccess: (status) => {
      keepNewest(client, status);
    },
  });
}

/** Why an update did not happen and what to do, in one or two sentences. */
export function describeFailure(
  t: Translate,
  locale: string,
  state: Extract<AppUpdateState, { kind: "failed" }>,
): string {
  if (state.reason !== "disk_full") return t(`app-update-failure-${state.reason}`);
  if (state.needed_bytes === null) return t("app-update-failure-disk_full-unknown");
  return t("app-update-failure-disk_full", { needed: formatBytes(locale, state.needed_bytes) });
}
