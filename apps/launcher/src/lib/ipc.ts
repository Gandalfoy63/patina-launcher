import type { Bootstrap } from "@patina/bindings/Bootstrap";
import type { CommandError } from "@patina/bindings/CommandError";
import type { DatFile } from "@patina/bindings/DatFile";
import type { EmulatorStatus } from "@patina/bindings/EmulatorStatus";
import type { GameDetail } from "@patina/bindings/GameDetail";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { ImportReport } from "@patina/bindings/ImportReport";
import type { LaunchOptions } from "@patina/bindings/LaunchOptions";
import type { LibraryFolder } from "@patina/bindings/LibraryFolder";
import type { PlatformEmulators } from "@patina/bindings/PlatformEmulators";
import type { Profile } from "@patina/bindings/Profile";
import type { ProtonDbSummary } from "@patina/bindings/ProtonDbSummary";
import type { ReorganizePlan } from "@patina/bindings/ReorganizePlan";
import type { ReorganizeReport } from "@patina/bindings/ReorganizeReport";
import type { RunnerInfo } from "@patina/bindings/RunnerInfo";
import type { Secret } from "@patina/bindings/Secret";
import type { SecretStatus } from "@patina/bindings/SecretStatus";
import type { Settings } from "@patina/bindings/Settings";
import type { SystemFileKind } from "@patina/bindings/SystemFileKind";
import type { SystemScan } from "@patina/bindings/SystemScan";
import type { TransferMode } from "@patina/bindings/TransferMode";
import type { UndoSummary } from "@patina/bindings/UndoSummary";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";

/** Every command error the backend returns has this shape. */
export function isCommandError(value: unknown): value is CommandError {
  return typeof value === "object" && value !== null && "code" in value && "detail" in value;
}

/** Wraps a failed command so TanStack Query sees an `Error` that keeps the code. */
export class PatinaError extends Error {
  readonly code: CommandError["code"];

  constructor(error: CommandError) {
    super(error.detail);
    this.code = error.code;
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (isCommandError(error)) throw new PatinaError(error);
    throw error instanceof Error ? error : new Error(String(error));
  }
}

/** A URL the webview can load for a local file, or null. */
export function fileUrl(path: string | null | undefined): string | null {
  return path ? convertFileSrc(path) : null;
}

export const api = {
  getBootstrap: () => call<Bootstrap>("get_bootstrap"),
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),
  listGames: () => call<GameSummary[]>("list_games"),
  getGame: (gameId: string) => call<GameDetail>("get_game", { gameId }),
  searchGames: (query: string) => call<string[]>("search_games", { query }),
  importLibrary: () => call<ImportReport>("import_library"),
  listLibraryFolders: () => call<LibraryFolder[]>("list_library_folders"),
  addLibraryFolder: (path: string) => call<void>("add_library_folder", { path }),
  removeLibraryFolder: (folderId: number) => call<void>("remove_library_folder", { folderId }),
  launchGame: (gameId: string) => call<void>("launch_game", { gameId }),
  stopGame: (gameId: string) => call<void>("stop_game", { gameId }),
  saveLaunchOptions: (gameId: string, options: LaunchOptions) =>
    call<void>("save_launch_options", { gameId, options }),
  listRunners: () => call<RunnerInfo[]>("list_runners"),
  installProtonGe: () => call<RunnerInfo>("install_proton_ge"),
  getProtonDb: (gameId: string) => call<ProtonDbSummary | null>("get_protondb", { gameId }),
  createShortcut: (gameId: string) => call<string[]>("create_shortcut", { gameId }),
  scanSystem: () => call<SystemScan>("scan_system"),
  completeOnboarding: (libraryPath: string | null) =>
    call<ImportReport>("complete_onboarding", { libraryPath }),
  createProfile: (name: string) => call<Profile>("create_profile", { name }),
  renameProfile: (profileId: string, name: string) =>
    call<void>("rename_profile", { profileId, name }),
  switchProfile: (profileId: string) => call<void>("switch_profile", { profileId }),
  deleteProfile: (profileId: string) => call<void>("delete_profile", { profileId }),
  listEmulators: () => call<PlatformEmulators[]>("list_emulators"),
  installEmulator: (emulatorId: string) => call<EmulatorStatus>("install_emulator", { emulatorId }),
  uninstallEmulator: (emulatorId: string) =>
    call<EmulatorStatus>("uninstall_emulator", { emulatorId }),
  importSystemFile: (emulatorId: string, kind: SystemFileKind, path: string) =>
    call<EmulatorStatus>("import_system_file", { emulatorId, kind, path }),
  listDats: () => call<DatFile[]>("list_dats"),
  importDat: (path: string) => call<DatFile[]>("import_dat", { path }),
  removeDat: (id: number) => call<DatFile[]>("remove_dat", { id }),
  getSecretStatus: () => call<SecretStatus>("get_secret_status"),
  setSecret: (secret: Secret, value: string) => call<SecretStatus>("set_secret", { secret, value }),
  removeSecret: (secret: Secret) => call<SecretStatus>("remove_secret", { secret }),
  refreshMetadata: () => call<void>("refresh_metadata"),
  planReorganization: () => call<ReorganizePlan>("plan_reorganization"),
  applyReorganization: (sourceIds: number[], mode: TransferMode) =>
    call<ReorganizeReport>("apply_reorganization", { sourceIds, mode }),
  getReorganizationUndo: () => call<UndoSummary | null>("get_reorganization_undo"),
  undoReorganization: () => call<ReorganizeReport>("undo_reorganization"),
};
