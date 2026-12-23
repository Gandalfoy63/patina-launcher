import type { Accounts } from "@patina/bindings/Accounts";
import type { AchievementsOverview } from "@patina/bindings/AchievementsOverview";
import type { Activity } from "@patina/bindings/Activity";
import type { AppliedSettings } from "@patina/bindings/AppliedSettings";
import type { AppUpdateStatus } from "@patina/bindings/AppUpdateStatus";
import type { AutoSplitterView } from "@patina/bindings/AutoSplitterView";
import type { BigPictureState } from "@patina/bindings/BigPictureState";
import type { Bootstrap } from "@patina/bindings/Bootstrap";
import type { CalendarEntry } from "@patina/bindings/CalendarEntry";
import type { CatalogGameDetail } from "@patina/bindings/CatalogGameDetail";
import type { Challenge } from "@patina/bindings/Challenge";
import type { ChatMessage } from "@patina/bindings/ChatMessage";
import type { ChatPage } from "@patina/bindings/ChatPage";
import type { ChatStatus } from "@patina/bindings/ChatStatus";
import type { Clip } from "@patina/bindings/Clip";
import type { Collection } from "@patina/bindings/Collection";
import type { CommandError } from "@patina/bindings/CommandError";
import type { Comment } from "@patina/bindings/Comment";
import type { CompatRating } from "@patina/bindings/CompatRating";
import type { Completion } from "@patina/bindings/Completion";
import type { Conversation } from "@patina/bindings/Conversation";
import type { CreateRequest } from "@patina/bindings/CreateRequest";
import type { DatFile } from "@patina/bindings/DatFile";
import type { DepotBuild } from "@patina/bindings/DepotBuild";
import type { DepotGameInLibrary } from "@patina/bindings/DepotGameInLibrary";
import type { DepotRecap } from "@patina/bindings/DepotRecap";
import type { DepotRequest } from "@patina/bindings/DepotRequest";
import type { DepotStatus } from "@patina/bindings/DepotStatus";
import type { DepotSystemFiles } from "@patina/bindings/DepotSystemFiles";
import type { Device } from "@patina/bindings/Device";
import type { DiscoverFeed } from "@patina/bindings/DiscoverFeed";
import type { DiscoverFilters } from "@patina/bindings/DiscoverFilters";
import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { DownloadItem } from "@patina/bindings/DownloadItem";
import type { DriveForecast } from "@patina/bindings/DriveForecast";
import type { DriveGame } from "@patina/bindings/DriveGame";
import type { EditedField } from "@patina/bindings/EditedField";
import type { EmulatorCompatibility } from "@patina/bindings/EmulatorCompatibility";
import type { EmulatorConfig } from "@patina/bindings/EmulatorConfig";
import type { EmulatorConfigDraft } from "@patina/bindings/EmulatorConfigDraft";
import type { EmulatorDataStatus } from "@patina/bindings/EmulatorDataStatus";
import type { EmulatorStatus } from "@patina/bindings/EmulatorStatus";
import type { FavouriteChange } from "@patina/bindings/FavouriteChange";
import type { Feature } from "@patina/bindings/Feature";
import type { Feedback } from "@patina/bindings/Feedback";
import type { FeedCursor } from "@patina/bindings/FeedCursor";
import type { FeedPage } from "@patina/bindings/FeedPage";
import type { Friendship } from "@patina/bindings/Friendship";
import type { GameArchive } from "@patina/bindings/GameArchive";
import type { GameCombos } from "@patina/bindings/GameCombos";
import type { GameCommunity } from "@patina/bindings/GameCommunity";
import type { GameDetail } from "@patina/bindings/GameDetail";
import type { GameDisplayFilter } from "@patina/bindings/GameDisplayFilter";
import type { GameInvite } from "@patina/bindings/GameInvite";
import type { GameLayout } from "@patina/bindings/GameLayout";
import type { GameMods } from "@patina/bindings/GameMods";
import type { GamePerformance } from "@patina/bindings/GamePerformance";
import type { GamePorts } from "@patina/bindings/GamePorts";
import type { GameReviews } from "@patina/bindings/GameReviews";
import type { GameSaveStates } from "@patina/bindings/GameSaveStates";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { GameSystemSettings } from "@patina/bindings/GameSystemSettings";
import type { GroupDetail } from "@patina/bindings/GroupDetail";
import type { GroupEvent } from "@patina/bindings/GroupEvent";
import type { GroupMessage } from "@patina/bindings/GroupMessage";
import type { GroupMessagePage } from "@patina/bindings/GroupMessagePage";
import type { GroupRole } from "@patina/bindings/GroupRole";
import type { GroupSummary } from "@patina/bindings/GroupSummary";
import type { GroupUpdate } from "@patina/bindings/GroupUpdate";
import type { HardwareInfo } from "@patina/bindings/HardwareInfo";
import type { HotkeyCombos } from "@patina/bindings/HotkeyCombos";
import type { HudPreset } from "@patina/bindings/HudPreset";
import type { ImportReport } from "@patina/bindings/ImportReport";
import type { ImportSummary } from "@patina/bindings/ImportSummary";
import type { LaunchOptions } from "@patina/bindings/LaunchOptions";
import type { LaunchScripts } from "@patina/bindings/LaunchScripts";
import type { Leaderboard } from "@patina/bindings/Leaderboard";
import type { LeaderboardMetric } from "@patina/bindings/LeaderboardMetric";
import type { LeaderboardPeriod } from "@patina/bindings/LeaderboardPeriod";
import type { LibraryFolder } from "@patina/bindings/LibraryFolder";
import type { LibraryStats } from "@patina/bindings/LibraryStats";
import type { MediaUse } from "@patina/bindings/MediaUse";
import type { ModioMod } from "@patina/bindings/ModioMod";
import type { ModioStatus } from "@patina/bindings/ModioStatus";
import type { Modpack } from "@patina/bindings/Modpack";
import type { ModpackDraft } from "@patina/bindings/ModpackDraft";
import type { ModpackInstall } from "@patina/bindings/ModpackInstall";
import type { ModpackSummary } from "@patina/bindings/ModpackSummary";
import type { MonthTime } from "@patina/bindings/MonthTime";
import type { MoveSuggestion } from "@patina/bindings/MoveSuggestion";
import type { MyProfile } from "@patina/bindings/MyProfile";
import type { NetplayHost } from "@patina/bindings/NetplayHost";
import type { NetplayInfo } from "@patina/bindings/NetplayInfo";
import type { NewChallenge } from "@patina/bindings/NewChallenge";
import type { NewChatMessage } from "@patina/bindings/NewChatMessage";
import type { NewGoal } from "@patina/bindings/NewGoal";
import type { NewGroupEvent } from "@patina/bindings/NewGroupEvent";
import type { NewPost } from "@patina/bindings/NewPost";
import type { NexusAccount } from "@patina/bindings/NexusAccount";
import type { NexusStatus } from "@patina/bindings/NexusStatus";
import type { Notification } from "@patina/bindings/Notification";
import type { OpenRequest } from "@patina/bindings/OpenRequest";
import type { OverlayState } from "@patina/bindings/OverlayState";
import type { OverlaySupport } from "@patina/bindings/OverlaySupport";
import type { People } from "@patina/bindings/People";
import type { PerformanceReport } from "@patina/bindings/PerformanceReport";
import type { PerformanceTools } from "@patina/bindings/PerformanceTools";
import type { PersonalRecap } from "@patina/bindings/PersonalRecap";
import type { PersonProfile } from "@patina/bindings/PersonProfile";
import type { PickedGame } from "@patina/bindings/PickedGame";
import type { PickRequest } from "@patina/bindings/PickRequest";
import type { Platform } from "@patina/bindings/Platform";
import type { PlatformEmulators } from "@patina/bindings/PlatformEmulators";
import type { PlatformFolderPreset } from "@patina/bindings/PlatformFolderPreset";
import type { PlatformFoldersReport } from "@patina/bindings/PlatformFoldersReport";
import type { PluginInfo } from "@patina/bindings/PluginInfo";
import type { PowerAction } from "@patina/bindings/PowerAction";
import type { PresenceGame } from "@patina/bindings/PresenceGame";
import type { PriceHistory } from "@patina/bindings/PriceHistory";
import type { PrivacySettings } from "@patina/bindings/PrivacySettings";
import type { Profile } from "@patina/bindings/Profile";
import type { ProfileLimits } from "@patina/bindings/ProfileLimits";
import type { ProfileUpdate } from "@patina/bindings/ProfileUpdate";
import type { Progression } from "@patina/bindings/Progression";
import type { ProtonDbSummary } from "@patina/bindings/ProtonDbSummary";
import type { PublicLinkStatus } from "@patina/bindings/PublicLinkStatus";
import type { PublishModpack } from "@patina/bindings/PublishModpack";
import type { QuickResumeStatus } from "@patina/bindings/QuickResumeStatus";
import type { QuotaUsage } from "@patina/bindings/QuotaUsage";
import type { ReactionUpdate } from "@patina/bindings/ReactionUpdate";
import type { RecentUnlock } from "@patina/bindings/RecentUnlock";
import type { RecorderStatus } from "@patina/bindings/RecorderStatus";
import type { RemapStatus } from "@patina/bindings/RemapStatus";
import type { ReorganizePlan } from "@patina/bindings/ReorganizePlan";
import type { ReorganizeReport } from "@patina/bindings/ReorganizeReport";
import type { ReviewUpdate } from "@patina/bindings/ReviewUpdate";
import type { RomPatch } from "@patina/bindings/RomPatch";
import type { Rsvp } from "@patina/bindings/Rsvp";
import type { RunCheck } from "@patina/bindings/RunCheck";
import type { RunnerInfo } from "@patina/bindings/RunnerInfo";
import type { SaveEntry } from "@patina/bindings/SaveEntry";
import type { SavesOverview } from "@patina/bindings/SavesOverview";
import type { ScanFormat } from "@patina/bindings/ScanFormat";
import type { ScanLookup } from "@patina/bindings/ScanLookup";
import type { ScreenshotGallery } from "@patina/bindings/ScreenshotGallery";
import type { Secret } from "@patina/bindings/Secret";
import type { SecretStatus } from "@patina/bindings/SecretStatus";
import type { SeriesCatalog } from "@patina/bindings/SeriesCatalog";
import type { SessionStatus } from "@patina/bindings/SessionStatus";
import type { SettingInput } from "@patina/bindings/SettingInput";
import type { Settings } from "@patina/bindings/Settings";
import type { SetupPlan } from "@patina/bindings/SetupPlan";
import type { ShaderCache } from "@patina/bindings/ShaderCache";
import type { ShaderPackStatus } from "@patina/bindings/ShaderPackStatus";
import type { SharedLayout } from "@patina/bindings/SharedLayout";
import type { SharedSaveState } from "@patina/bindings/SharedSaveState";
import type { SmartFilter } from "@patina/bindings/SmartFilter";
import type { SpeedrunView } from "@patina/bindings/SpeedrunView";
import type { StoreMediaPaths } from "@patina/bindings/StoreMediaPaths";
import type { SunshineStatus } from "@patina/bindings/SunshineStatus";
import type { SystemCapabilities } from "@patina/bindings/SystemCapabilities";
import type { SystemFileKind } from "@patina/bindings/SystemFileKind";
import type { SystemInfo } from "@patina/bindings/SystemInfo";
import type { SystemScan } from "@patina/bindings/SystemScan";
import type { TasteView } from "@patina/bindings/TasteView";
import type { Theme } from "@patina/bindings/Theme";
import type { TimerAction } from "@patina/bindings/TimerAction";
import type { Track } from "@patina/bindings/Track";
import type { TransferMode } from "@patina/bindings/TransferMode";
import type { UndoSummary } from "@patina/bindings/UndoSummary";
import type { YearInReview } from "@patina/bindings/YearInReview";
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

async function call<T>(
  command: string,
  args?: Record<string, unknown> | Uint8Array,
  headers?: Record<string, string>,
): Promise<T> {
  try {
    return await invoke<T>(command, args, headers ? { headers } : undefined);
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
  /** Opens an `https` page in the system's browser. */
  openLink: (url: string) => call<void>("open_link", { url }),
  getBigPicture: () => call<BigPictureState>("get_big_picture"),
  getPeople: () => call<People>("get_people"),
  getPerson: (userId: number) => call<PersonProfile>("get_person", { userId }),
  getMySocialProfile: () => call<MyProfile>("get_my_social_profile"),
  updateSocialProfile: (update: ProfileUpdate) => call<void>("update_social_profile", { update }),
  updatePrivacy: (privacy: PrivacySettings) => call<void>("update_privacy", { privacy }),
  setGameHidden: (gameId: string, isHidden: boolean) =>
    call<void>("set_game_hidden", { gameId, isHidden }),
  addFriend: (userId: number) => call<Friendship>("add_friend", { userId }),
  removeFriend: (userId: number) => call<void>("remove_friend", { userId }),
  reportActivity: () => call<void>("report_activity"),
  getFeed: (before: FeedCursor | null) => call<FeedPage>("get_feed", { before }),
  createPost: (post: NewPost) => call<Activity>("create_post", { post }),
  removeActivity: (activityId: number) => call<void>("remove_activity", { activityId }),
  reactToActivity: (activityId: number, update: ReactionUpdate) =>
    call<void>("react_to_activity", { activityId, update }),
  getComments: (activityId: number) => call<Comment[]>("get_comments", { activityId }),
  addComment: (activityId: number, body: string) => call<void>("add_comment", { activityId, body }),
  deleteComment: (commentId: number) => call<void>("delete_comment", { commentId }),
  getReviews: (gameKey: string) => call<GameReviews>("get_reviews", { gameKey }),
  saveReview: (review: ReviewUpdate) => call<void>("save_review", { review }),
  deleteReview: (gameKey: string) => call<void>("delete_review", { gameKey }),
  getChatStatus: () => call<ChatStatus>("get_chat_status"),
  getConversations: () => call<Conversation[]>("get_conversations"),
  getGroupEvents: (groupId: number) => call<GroupEvent[]>("get_group_events", { groupId }),
  getUpcomingEvents: () => call<GroupEvent[]>("get_upcoming_events"),
  createGroupEvent: (groupId: number, event: NewGroupEvent) =>
    call<void>("create_group_event", { groupId, event }),
  updateGroupEvent: (eventId: number, event: NewGroupEvent) =>
    call<void>("update_group_event", { eventId, event }),
  deleteGroupEvent: (eventId: number) => call<void>("delete_group_event", { eventId }),
  answerGroupEvent: (eventId: number, rsvp: Rsvp | null) =>
    call<void>("answer_group_event", { eventId, rsvp }),
  getGroupLeaderboard: (groupId: number, metric: LeaderboardMetric, period: LeaderboardPeriod) =>
    call<Leaderboard>("get_group_leaderboard", { groupId, metric, period }),
  getGameLeaderboard: (gameId: string, metric: LeaderboardMetric, period: LeaderboardPeriod) =>
    call<Leaderboard>("get_game_leaderboard", { gameId, metric, period }),
  getChallenges: () => call<Challenge[]>("get_challenges"),
  createChallenge: (groupId: number, challenge: NewChallenge) =>
    call<void>("create_challenge", { groupId, challenge }),
  deleteChallenge: (challengeId: number) => call<void>("delete_challenge", { challengeId }),
  getReviewYears: () =>
    call<number[]>("get_review_years", { utcOffsetMinutes: utcOffsetMinutes() }),
  getYearInReview: (year: number) =>
    call<YearInReview>("get_year_in_review", { year, utcOffsetMinutes: utcOffsetMinutes() }),
  getPersonalRecap: (year: number) => call<PersonalRecap>("get_personal_recap", { year }),
  getDepotRecap: (year: number) => call<DepotRecap>("get_depot_recap", { year }),
  getPublicLink: () => call<PublicLinkStatus>("get_public_link"),
  createPublicLink: () => call<string>("create_public_link"),
  deletePublicLink: () => call<void>("delete_public_link"),
  getGroups: () => call<GroupSummary[]>("get_groups"),
  getGroup: (groupId: number) => call<GroupDetail>("get_group", { groupId }),
  createGroup: (update: GroupUpdate) => call<GroupSummary>("create_group", { update }),
  updateGroup: (groupId: number, update: GroupUpdate) =>
    call<void>("update_group", { groupId, update }),
  deleteGroup: (groupId: number) => call<void>("delete_group", { groupId }),
  joinGroup: (groupId: number) => call<void>("join_group", { groupId }),
  inviteToGroup: (groupId: number, userId: number) =>
    call<void>("invite_to_group", { groupId, userId }),
  cancelGroupInvite: (groupId: number, userId: number) =>
    call<void>("cancel_group_invite", { groupId, userId }),
  removeGroupMember: (groupId: number, userId: number) =>
    call<void>("remove_group_member", { groupId, userId }),
  setGroupRole: (groupId: number, userId: number, role: GroupRole) =>
    call<void>("set_group_role", { groupId, userId, role }),
  setGroupGame: (groupId: number, game: PresenceGame, isAdded: boolean) =>
    call<void>("set_group_game", { groupId, game, isAdded }),
  getGroupMessages: (groupId: number, beforeId: number | null) =>
    call<GroupMessagePage>("get_group_messages", { groupId, beforeId }),
  sendGroupMessage: (groupId: number, message: NewChatMessage) =>
    call<GroupMessage>("send_group_message", { groupId, message }),
  markGroupRead: (groupId: number) => call<void>("mark_group_read", { groupId }),
  deleteGroupMessage: (groupId: number, messageId: number) =>
    call<void>("delete_group_message", { groupId, messageId }),
  getConversation: (userId: number, beforeId: number | null) =>
    call<ChatPage>("get_conversation", { userId, beforeId }),
  sendChatMessage: (userId: number, message: NewChatMessage) =>
    call<ChatMessage>("send_chat_message", { userId, message }),
  markConversationRead: (userId: number) => call<void>("mark_conversation_read", { userId }),
  deleteChatMessage: (messageId: number) => call<void>("delete_chat_message", { messageId }),
  reportChatMessage: (messageId: number) => call<void>("report_chat_message", { messageId }),
  setChatBlocked: (userId: number, isBlocked: boolean) =>
    call<void>("set_chat_blocked", { userId, isBlocked }),
  getNetplayInfo: (gameId: string) => call<NetplayInfo>("get_netplay_info", { gameId }),
  hostNetplay: (gameId: string, host: NetplayHost, friendIds: number[]) =>
    call<void>("host_netplay", { gameId, host, friendIds }),
  inviteFriends: (gameId: string, friendIds: number[]) =>
    call<void>("invite_friends", { gameId, friendIds }),
  getInvites: () => call<GameInvite[]>("get_invites"),
  getDiscordLogin: (url: string) => call<boolean>("get_discord_login", { url }),
  getDepotQuota: () => call<QuotaUsage | null>("get_depot_quota"),
  checkAppUpdate: () => call<AppUpdateStatus>("check_app_update"),
  getAppUpdate: () => call<AppUpdateStatus>("get_app_update"),
  installAppUpdate: (waitsForGame: boolean) =>
    call<AppUpdateStatus>("install_app_update", { waitsForGame }),
  repairApp: () => call<AppUpdateStatus>("repair_app"),
  cancelAppUpdate: () => call<AppUpdateStatus>("cancel_app_update"),
  dismissAppUpdate: () => call<AppUpdateStatus>("dismiss_app_update"),
  showAppUpdate: () => call<AppUpdateStatus>("show_app_update"),
  openAppUpdateLog: () => call<void>("open_app_update_log"),
  confirmAppStarted: () => call<void>("confirm_app_started"),
  editGame: (gameId: string, title: string | null, tags: string[] | null) =>
    call<GameDetail>("edit_game", { gameId, title, tags }),
  setGameArt: (gameId: string, field: EditedField, path: string) =>
    call<GameDetail>("set_game_art", { gameId, field, path }),
  resetGameEdit: (gameId: string, field: EditedField) =>
    call<GameDetail>("reset_game_edit", { gameId, field }),
  listCollections: () => call<Collection[]>("list_collections"),
  listThemes: () => call<Theme[]>("list_themes"),
  exportBackup: (path: string) => call<void>("export_backup", { path }),
  importBackup: (path: string) => call<ImportSummary>("import_backup", { path }),
  getScreenshots: (gameId: string) => call<ScreenshotGallery>("get_screenshots", { gameId }),
  getClips: (gameId: string) => call<Clip[]>("get_clips", { gameId }),
  deleteClip: (clipId: number) => call<void>("delete_clip", { clipId }),
  saveClip: () => call<Clip>("save_clip"),
  getRecorderStatus: () => call<RecorderStatus>("get_recorder_status"),
  installFfmpeg: () => call<RecorderStatus>("install_ffmpeg"),
  getOverlayState: () => call<OverlayState | null>("get_overlay_state"),
  hideOverlay: () => call<void>("hide_overlay"),
  takeScreenshot: () => call<void>("take_screenshot"),
  getOverlaySupport: (gameId: string) => call<OverlaySupport>("get_overlay_support", { gameId }),
  listPlugins: () => call<PluginInfo[]>("list_plugins"),
  installPlugin: (folder: string) => call<PluginInfo>("install_plugin", { folder }),
  approvePlugin: (pluginId: string) => call<void>("approve_plugin", { pluginId }),
  setPluginEnabled: (pluginId: string, isEnabled: boolean) =>
    call<void>("set_plugin_enabled", { pluginId, isEnabled }),
  removePlugin: (pluginId: string) => call<void>("remove_plugin", { pluginId }),
  getGameMods: (gameId: string) => call<GameMods>("get_game_mods", { gameId }),
  installModFile: (gameId: string, path: string, subfolder: string | null) =>
    call<void>("install_mod_file", { gameId, path, subfolder }),
  setModEnabled: (gameId: string, modId: number, isEnabled: boolean) =>
    call<void>("set_mod_enabled", { gameId, modId, isEnabled }),
  setModOrder: (gameId: string, modIds: number[]) =>
    call<void>("set_mod_order", { gameId, modIds }),
  removeMod: (gameId: string, modId: number) => call<void>("remove_mod", { gameId, modId }),
  createModProfile: (gameId: string, name: string) =>
    call<void>("create_mod_profile", { gameId, name }),
  renameModProfile: (gameId: string, profileId: number, name: string) =>
    call<void>("rename_mod_profile", { gameId, profileId, name }),
  activateModProfile: (gameId: string, profileId: number) =>
    call<void>("activate_mod_profile", { gameId, profileId }),
  deleteModProfile: (gameId: string, profileId: number) =>
    call<void>("delete_mod_profile", { gameId, profileId }),
  getModioStatus: (gameId: string) => call<ModioStatus>("get_modio_status", { gameId }),
  linkModioGame: (gameId: string, modioGameId: number) =>
    call<void>("link_modio_game", { gameId, modioGameId }),
  searchModioMods: (gameId: string, query: string) =>
    call<ModioMod[]>("search_modio_mods", { gameId, query }),
  installModioMod: (gameId: string, modioModId: number) =>
    call<void>("install_modio_mod", { gameId, modioModId }),
  getNexusStatus: (gameId: string) => call<NexusStatus>("get_nexus_status", { gameId }),
  nexusSignIn: () => call<NexusAccount>("nexus_sign_in"),
  nexusSignOut: () => call<void>("nexus_sign_out"),
  linkNexusGame: (gameId: string, domain: string) =>
    call<void>("link_nexus_game", { gameId, domain }),
  getShaderPackStatus: () => call<ShaderPackStatus>("get_shader_pack_status"),
  installShaderPack: () => call<ShaderPackStatus>("install_shader_pack"),
  getGameDisplayFilter: (gameId: string) =>
    call<GameDisplayFilter>("get_game_display_filter", { gameId }),
  setGameDisplayFilter: (gameId: string, isEnabled: boolean) =>
    call<GameDisplayFilter>("set_game_display_filter", { gameId, isEnabled }),
  listRomPatches: (gameId: string) => call<RomPatch[]>("list_rom_patches", { gameId }),
  addRomPatch: (gameId: string, path: string) =>
    call<RomPatch[]>("add_rom_patch", { gameId, path }),
  setActiveRomPatch: (gameId: string, patchId: number | null) =>
    call<RomPatch[]>("set_active_rom_patch", { gameId, patchId }),
  deleteRomPatch: (gameId: string, patchId: number) =>
    call<RomPatch[]>("delete_rom_patch", { gameId, patchId }),
  resumeGame: (gameId: string) => call<void>("resume_game", { gameId }),
  getQuickResume: (gameId: string) => call<QuickResumeStatus>("get_quick_resume", { gameId }),
  deleteQuickResume: (gameId: string) => call<void>("delete_quick_resume", { gameId }),
  exportGameToDrive: (gameId: string, destination: string) =>
    call<string>("export_game_to_drive", { gameId, destination }),
  inspectDriveGame: (folder: string) => call<DriveGame>("inspect_drive_game", { folder }),
  installFromDrive: (folder: string, libraryFolderId: number) =>
    call<void>("install_from_drive", { folder, libraryFolderId }),
  getSpeedrun: (gameId: string) => call<SpeedrunView>("get_speedrun", { gameId }),
  createSplits: (gameId: string, category: string, names: string[]) =>
    call<SpeedrunView>("create_splits", { gameId, category, names }),
  importSplits: (gameId: string, path: string) =>
    call<SpeedrunView>("import_splits", { gameId, path }),
  speedrunAction: (gameId: string, action: TimerAction) =>
    call<SpeedrunView>("speedrun_action", { gameId, action }),
  getAutoSplitter: (gameId: string) => call<AutoSplitterView>("get_auto_splitter", { gameId }),
  setAutoSplitter: (gameId: string, path: string) =>
    call<AutoSplitterView>("set_auto_splitter", { gameId, path }),
  removeAutoSplitter: (gameId: string) =>
    call<AutoSplitterView>("remove_auto_splitter", { gameId }),
  setAutoSplitterSetting: (gameId: string, key: string, value: SettingInput) =>
    call<AutoSplitterView>("set_auto_splitter_setting", { gameId, key, value }),
  allowAutoSplitterProcess: (gameId: string, name: string, isAllowed: boolean) =>
    call<AutoSplitterView>("allow_auto_splitter_process", { gameId, name, isAllowed }),
  readScreenshot: (gameId: string, path: string) =>
    call<ArrayBuffer>("read_screenshot", { gameId, path }),
  saveEditedScreenshot: (gameId: string, bytes: Uint8Array) =>
    call<string>("save_edited_screenshot", bytes, { "x-patina-game-id": gameId }),
  getSoundtrack: (gameId: string) => call<Track[]>("get_soundtrack", { gameId }),
  sendQuickState: (gameId: string, isSave: boolean) =>
    call<void>("send_quick_state", { gameId, isSave }),
  setQuickPower: (gameId: string, isOn: boolean) => call<void>("set_quick_power", { gameId, isOn }),
  setQuickFpsLimit: (gameId: string, fps: number | null) =>
    call<void>("set_quick_fps_limit", { gameId, fps }),
  setQuickHud: (gameId: string, preset: HudPreset | null) =>
    call<void>("set_quick_hud", { gameId, preset }),
  setQuickPowerLimit: (gameId: string, watts: number | null) =>
    call<void>("set_quick_power_limit", { gameId, watts }),
  setQuickResolutionScale: (gameId: string, scale: number | null) =>
    call<void>("set_quick_resolution_scale", { gameId, scale }),
  getSystemCapabilities: () => call<SystemCapabilities>("get_system_capabilities"),
  getGameSystemSettings: (gameId: string) =>
    call<GameSystemSettings>("get_game_system_settings", { gameId }),
  setGameSystemSettings: (gameId: string, settings: GameSystemSettings) =>
    call<GameSystemSettings>("set_game_system_settings", { gameId, settings }),
  getGameArchive: (gameId: string) => call<GameArchive | null>("get_game_archive", { gameId }),
  archiveGame: (gameId: string, libraryFolderId: number) =>
    call<GameArchive>("archive_game", { gameId, libraryFolderId }),
  restoreGame: (gameId: string) => call<void>("restore_game", { gameId }),
  deleteGameArchive: (gameId: string) => call<void>("delete_game_archive", { gameId }),
  getMoveSuggestions: () => call<MoveSuggestion[]>("get_move_suggestions"),
  getMovableGame: (gameId: string) => call<string | null>("get_movable_game", { gameId }),
  moveGame: (gameId: string, libraryFolderId: number) =>
    call<void>("move_game", { gameId, libraryFolderId }),
  getSpaceForecast: () => call<DriveForecast[]>("get_space_forecast"),
  getObsScenes: () => call<string[]>("get_obs_scenes"),
  getNowPlayingPath: () => call<string>("get_now_playing_path"),
  listMyDevices: () => call<Device[]>("list_my_devices"),
  wakeDevice: (keyId: number) => call<void>("wake_device", { keyId }),
  getSunshineStatus: () => call<SunshineStatus>("get_sunshine_status"),
  registerSunshineGames: () => call<SunshineStatus>("register_sunshine_games"),
  unregisterSunshineGames: () => call<SunshineStatus>("unregister_sunshine_games"),
  getGamePorts: (gameId: string) => call<GamePorts>("get_game_ports", { gameId }),
  installNativePort: (gameId: string, portId: string) =>
    call<GamePorts>("install_native_port", { gameId, portId }),
  uninstallNativePort: (gameId: string, portId: string) =>
    call<GamePorts>("uninstall_native_port", { gameId, portId }),
  getGameScans: (gameId: string) => call<ScanLookup | null>("get_game_scans", { gameId }),
  getScanFile: (mediaId: number, format: ScanFormat) =>
    call<string>("get_scan_file", { mediaId, format }),
  openScanManual: (mediaId: number) => call<void>("open_scan_manual", { mediaId }),
  readScanManual: (mediaId: number) => call<ArrayBuffer>("read_scan_manual", { mediaId }),
  getSeriesGames: (name: string) => call<SeriesCatalog>("get_series_games", { name }),
  getGameSaveStates: (gameId: string) => call<GameSaveStates>("get_game_save_states", { gameId }),
  sendSaveState: (gameId: string, fileName: string, recipientId: number, note: string) =>
    call<SharedSaveState>("send_save_state", { gameId, fileName, recipientId, note }),
  installSaveState: (gameId: string, stateId: number) =>
    call<string>("install_save_state", { gameId, stateId }),
  deleteSaveState: (stateId: number) => call<void>("delete_save_state", { stateId }),
  pickGames: (request: PickRequest) => call<PickedGame[]>("pick_games", { request }),
  spinBacklogRoulette: (seen: string[], seed: number) =>
    call<PickedGame | null>("spin_backlog_roulette", { seen, seed }),
  skipGameTonight: (gameId: string) => call<void>("skip_game_tonight", { gameId }),
  listDepotBuilds: (depotGameId: string) =>
    call<DepotBuild[]>("list_depot_builds", { depotGameId }),
  installDepotVersion: (depotGameId: string, buildId: string) =>
    call<DownloadItem>("install_depot_version", { depotGameId, buildId, libraryFolderId: null }),
  getRemapStatus: () => call<RemapStatus>("get_remap_status"),
  getGameLayout: (gameId: string) => call<GameLayout | null>("get_game_layout", { gameId }),
  saveGameLayout: (gameId: string, layout: GameLayout | null) =>
    call<void>("save_game_layout", { gameId, layout }),
  listSharedLayouts: (gameKey: string) => call<SharedLayout[]>("list_shared_layouts", { gameKey }),
  shareLayout: (gameId: string, gameKey: string, notes: string) =>
    call<SharedLayout>("share_layout", { gameId, gameKey, notes }),
  applySharedLayout: (gameId: string, gameKey: string, layoutId: number) =>
    call<void>("use_shared_layout", { gameId, gameKey, layoutId }),
  rateSharedLayout: (layoutId: number, isPositive: boolean | null) =>
    call<SharedLayout>("rate_shared_layout", { layoutId, isPositive }),
  deleteSharedLayout: (layoutId: number) => call<void>("delete_shared_layout", { layoutId }),
  getControllerCombos: (gameId: string) => call<GameCombos>("get_controller_combos", { gameId }),
  saveGameControllerCombos: (gameId: string, combos: HotkeyCombos | null) =>
    call<void>("save_game_controller_combos", { gameId, combos }),
  getLaunchScripts: (gameId: string) => call<LaunchScripts>("get_launch_scripts", { gameId }),
  saveLaunchScripts: (gameId: string, scripts: LaunchScripts) =>
    call<void>("save_launch_scripts", { gameId, scripts }),
  getProgression: () => call<Progression>("get_progression"),
  addGoal: (goal: NewGoal) => call<void>("add_goal", { goal }),
  deleteGoal: (goalId: number) => call<void>("delete_goal", { goalId }),
  getPerformanceTools: () => call<PerformanceTools>("get_performance_tools"),
  installMangohud: () => call<PerformanceTools>("install_mangohud"),
  listPerformanceReports: (gameId: string) =>
    call<PerformanceReport[]>("list_performance_reports", { gameId }),
  deletePerformanceReport: (reportId: number) =>
    call<void>("delete_performance_report", { reportId }),
  sharePerformanceReport: (reportId: number, gameKey: string) =>
    call<PerformanceReport>("share_performance_report", { reportId, gameKey }),
  getGamePerformance: (gameKey: string) =>
    call<GamePerformance>("get_game_performance", { gameKey }),
  checkCanRun: (gameId: string) => call<RunCheck>("check_can_run", { gameId }),
  getHardwareInfo: () => call<HardwareInfo>("get_hardware_info"),
  getEmulatorData: (gameId: string) => call<EmulatorDataStatus>("get_emulator_data", { gameId }),
  listShaderCaches: (gameId: string) => call<ShaderCache[]>("list_shader_caches", { gameId }),
  shareShaderCache: (gameId: string) => call<ShaderCache>("share_shader_cache", { gameId }),
  installShaderCache: (gameId: string, cacheId: number) =>
    call<void>("install_shader_cache", { gameId, cacheId }),
  restoreShaderCache: (gameId: string) => call<boolean>("restore_shader_cache", { gameId }),
  deleteShaderCache: (cacheId: number) => call<void>("delete_shader_cache", { cacheId }),
  listEmulatorConfigs: (gameId: string) =>
    call<EmulatorConfig[]>("list_emulator_configs", { gameId }),
  applyEmulatorConfig: (gameId: string, configId: number) =>
    call<AppliedSettings>("apply_emulator_config", { gameId, configId }),
  clearEmulatorConfig: (gameId: string) => call<void>("clear_emulator_config", { gameId }),
  shareEmulatorConfig: (gameId: string, draft: EmulatorConfigDraft) =>
    call<EmulatorConfig>("share_emulator_config", { gameId, draft }),
  updateEmulatorConfig: (gameId: string, configId: number, draft: EmulatorConfigDraft) =>
    call<EmulatorConfig>("update_emulator_config", { gameId, configId, draft }),
  deleteEmulatorConfig: (configId: number) => call<void>("delete_emulator_config", { configId }),
  rateEmulatorConfig: (configId: number, isPositive: boolean | null) =>
    call<EmulatorConfig>("rate_emulator_config", { configId, isPositive }),
  listModpacks: (gameKey: string) => call<ModpackSummary[]>("list_modpacks", { gameKey }),
  getModpack: (modpackId: number) => call<Modpack>("get_modpack", { modpackId }),
  getModpackDraft: (gameId: string) => call<ModpackDraft>("get_modpack_draft", { gameId }),
  publishModpack: (gameId: string, request: PublishModpack) =>
    call<ModpackSummary>("publish_modpack", { gameId, request }),
  deleteModpack: (modpackId: number) => call<void>("delete_modpack", { modpackId }),
  rateModpack: (modpackId: number, isPositive: boolean | null) =>
    call<ModpackSummary>("rate_modpack", { modpackId, isPositive }),
  getModpackComments: (modpackId: number) => call<Comment[]>("get_modpack_comments", { modpackId }),
  addModpackComment: (modpackId: number, body: string) =>
    call<void>("add_modpack_comment", { modpackId, body }),
  deleteModpackComment: (commentId: number) => call<void>("delete_modpack_comment", { commentId }),
  installModpack: (gameId: string, modpackId: number) =>
    call<ModpackInstall>("install_modpack", { gameId, modpackId }),
  setOverlayInjection: (gameId: string, isOptedIn: boolean) =>
    call<void>("set_overlay_injection", { gameId, isOptedIn }),
  addScreenshots: (gameId: string, paths: string[]) =>
    call<void>("add_screenshots", { gameId, paths }),
  deleteScreenshot: (gameId: string, path: string) =>
    call<void>("delete_screenshot", { gameId, path }),
  uploadScreenshot: (gameId: string, path: string) =>
    call<void>("upload_screenshot", { gameId, path }),
  downloadScreenshot: (gameId: string, screenshotId: string) =>
    call<void>("download_screenshot", { gameId, screenshotId }),
  deleteDepotScreenshot: (screenshotId: string) =>
    call<void>("delete_depot_screenshot", { screenshotId }),
  getGameCommunity: (gameId: string) => call<GameCommunity>("get_game_community", { gameId }),
  getGameCompatibility: (gameId: string) =>
    call<EmulatorCompatibility>("get_game_compatibility", { gameId }),
  saveCompatReport: (gameId: string, rating: CompatRating, note: string) =>
    call<void>("save_compat_report", { gameId, rating, note }),
  deleteCompatReport: (gameId: string, emulatorId: string) =>
    call<void>("delete_compat_report", { gameId, emulatorId }),
  importTheme: (path: string) => call<Theme>("import_theme", { path }),
  deleteTheme: (themeId: string) => call<void>("delete_theme", { themeId }),
  createCollection: (name: string, filter: SmartFilter | null) =>
    call<string>("create_collection", { name, filter }),
  renameCollection: (collectionId: string, name: string) =>
    call<void>("rename_collection", { collectionId, name }),
  deleteCollection: (collectionId: string) => call<void>("delete_collection", { collectionId }),
  setCollectionMember: (collectionId: string, gameId: string, isMember: boolean) =>
    call<void>("set_collection_member", { collectionId, gameId, isMember }),
  startDiscordLogin: (url: string) => call<void>("start_discord_login", { url }),
  acceptInvite: (inviteId: number) => call<void>("accept_invite", { inviteId }),
  declineInvite: (inviteId: number) => call<void>("decline_invite", { inviteId }),
  setBigPicture: (isOn: boolean) => call<BigPictureState>("set_big_picture", { isOn }),
  getGamePrices: (gameId: string) => call<PriceHistory | null>("get_game_prices", { gameId }),
  getCatalogPrices: (catalogId: string) =>
    call<PriceHistory | null>("get_catalog_prices", { catalogId }),
  setGameNight: (isOn: boolean) => call<BigPictureState>("set_game_night", { isOn }),
  setGameNightSeat: (controller: number, profileId: string | null) =>
    call<BigPictureState>("set_game_night_seat", { controller, profileId }),
  getSystemInfo: () => call<SystemInfo>("get_system_info"),
  powerAction: (action: PowerAction) => call<void>("power_action", { action }),
  installSession: () => call<SessionStatus>("install_session"),
  removeSession: () => call<SessionStatus>("remove_session"),
  addToAppMenu: () => call<SystemInfo>("add_to_app_menu"),
  updateSettings: (settings: Settings) => call<Settings>("update_settings", { settings }),
  listGames: () => call<GameSummary[]>("list_games"),
  getGame: (gameId: string) => call<GameDetail>("get_game", { gameId }),
  searchGames: (query: string) => call<string[]>("search_games", { query }),
  importLibrary: () => call<ImportReport>("import_library"),
  listLibraryFolders: () => call<LibraryFolder[]>("list_library_folders"),
  addLibraryFolder: (path: string) => call<void>("add_library_folder", { path }),
  removeLibraryFolder: (folderId: number) => call<void>("remove_library_folder", { folderId }),
  listPlatformFolderPresets: () => call<PlatformFolderPreset[]>("list_platform_folder_presets"),
  createPlatformFolders: (folderId: number, platforms: Platform[], withFormats: boolean) =>
    call<PlatformFoldersReport>("create_platform_folders", { folderId, platforms, withFormats }),
  launchGame: (gameId: string) => call<void>("launch_game", { gameId }),
  installFromStore: (gameId: string) => call<void>("install_from_store", { gameId }),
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
  switchProfile: (profileId: string, pin?: string) =>
    call<void>("switch_profile", { profileId, pin: pin ?? null }),
  setProfileLimits: (profileId: string, limits: ProfileLimits) =>
    call<void>("set_profile_limits", { profileId, limits }),
  setProfilePin: (profileId: string, pin: string | null) =>
    call<void>("set_profile_pin", { profileId, pin }),
  deleteProfile: (profileId: string) => call<void>("delete_profile", { profileId }),
  listEmulators: () => call<PlatformEmulators[]>("list_emulators"),
  installEmulator: (emulatorId: string) => call<EmulatorStatus>("install_emulator", { emulatorId }),
  uninstallEmulator: (emulatorId: string) =>
    call<EmulatorStatus>("uninstall_emulator", { emulatorId }),
  importSystemFile: (emulatorId: string, kind: SystemFileKind, path: string) =>
    call<EmulatorStatus>("import_system_file", { emulatorId, kind, path }),
  depotSystemFiles: () => call<DepotSystemFiles>("depot_system_files"),
  installSystemFileFromDepot: (emulatorId: string, kind: SystemFileKind) =>
    call<EmulatorStatus>("install_system_file_from_depot", { emulatorId, kind }),
  listDats: () => call<DatFile[]>("list_dats"),
  importDat: (path: string) => call<DatFile[]>("import_dat", { path }),
  removeDat: (id: number) => call<DatFile[]>("remove_dat", { id }),
  getAccounts: () => call<Accounts>("get_accounts"),
  steamSignIn: () => call<Accounts>("steam_sign_in"),
  steamSignOut: () => call<Accounts>("steam_sign_out"),
  setRetroAchievementsUser: (user: string) =>
    call<Accounts>("set_retroachievements_user", { user }),
  removeRetroAchievementsUser: () => call<Accounts>("remove_retroachievements_user"),
  getSecretStatus: () => call<SecretStatus>("get_secret_status"),
  setSecret: (secret: Secret, value: string) => call<SecretStatus>("set_secret", { secret, value }),
  removeSecret: (secret: Secret) => call<SecretStatus>("remove_secret", { secret }),
  refreshMetadata: () => call<void>("refresh_metadata"),
  planReorganization: () => call<ReorganizePlan>("plan_reorganization"),
  applyReorganization: (sourceIds: number[], mode: TransferMode) =>
    call<ReorganizeReport>("apply_reorganization", { sourceIds, mode }),
  getReorganizationUndo: () => call<UndoSummary | null>("get_reorganization_undo"),
  undoReorganization: () => call<ReorganizeReport>("undo_reorganization"),
  getDiscover: (filters: DiscoverFilters) => call<DiscoverFeed>("get_discover", { filters }),
  refreshCatalog: (isForced: boolean) => call<void>("refresh_catalog", { isForced }),
  getCatalogGame: (catalogId: string) => call<CatalogGameDetail>("get_catalog_game", { catalogId }),
  getStoreMedia: (catalogId: string, wanted: MediaUse) =>
    call<StoreMediaPaths>("get_store_media", { catalogId, wanted }),
  setWishlisted: (catalogId: string, isWishlisted: boolean) =>
    call<void>("set_wishlisted", { catalogId, isWishlisted }),
  getWishlist: () => call<DiscoverItem[]>("get_wishlist"),
  getCalendar: () => call<CalendarEntry[]>("get_calendar"),
  getTaste: () => call<TasteView>("get_taste"),
  setTasteWeight: (feature: Feature, weight: number | null) =>
    call<void>("set_taste_weight", { feature, weight }),
  setFavourite: (change: FavouriteChange) => call<void>("set_favourite", { change }),
  getFavouriteCandidates: () => call<DiscoverItem[]>("get_favourite_candidates"),
  setCompletion: (gameId: string, completion: Completion | null) =>
    call<void>("set_completion", { gameId, completion }),
  getCompletion: (gameId: string) => call<Completion | null>("get_completion", { gameId }),
  setFeedback: (itemKey: string, feedback: Feedback | null) =>
    call<void>("set_feedback", { itemKey, feedback }),
  getFeedback: (itemKey: string) => call<Feedback | null>("get_feedback", { itemKey }),
  getLibraryStats: () =>
    call<LibraryStats>("get_library_stats", { utcOffsetMinutes: utcOffsetMinutes() }),
  getGameHistory: (gameId: string) =>
    call<MonthTime[]>("get_game_history", { gameId, utcOffsetMinutes: utcOffsetMinutes() }),
  getRecentUnlocks: () => call<RecentUnlock[]>("get_recent_unlocks"),
  getAchievements: (gameId: string, isRefresh: boolean) =>
    call<AchievementsOverview>("get_achievements", { gameId, isRefresh }),
  setSelfReportedAchievement: (gameId: string, apiName: string, isUnlocked: boolean) =>
    call<void>("set_self_reported_achievement", { gameId, apiName, isUnlocked }),
  getSaves: (gameId: string) => call<SavesOverview>("get_saves", { gameId }),
  backUpSaves: (gameId: string) => call<SaveEntry | null>("back_up_saves", { gameId }),
  restoreSaves: (gameId: string, snapshotId: string, isLocal: boolean) =>
    call<number>("restore_saves", { gameId, snapshotId, isLocal }),
  depotStatus: () => call<DepotStatus>("depot_status"),
  linkDepot: (link: string) => call<DepotStatus>("link_depot", { link }),
  unlinkDepot: () => call<void>("unlink_depot"),
  syncDepot: () => call<number>("sync_depot"),
  takePendingDepotLink: () => call<string | null>("take_pending_depot_link"),
  listDownloads: () => call<DownloadItem[]>("list_downloads"),
  startDownload: (depotGameId: string, isBackground = false) =>
    call<DownloadItem>("start_download", { depotGameId, libraryFolderId: null, isBackground }),
  updateGame: (gameId: string) => call<DownloadItem>("update_game", { gameId }),
  depotRequests: () => call<DepotRequest[]>("depot_requests"),
  listNotifications: () => call<Notification[]>("list_notifications"),
  markNotificationsRead: () => call<null>("mark_notifications_read"),
  clearNotifications: () => call<null>("clear_notifications"),
  depotGameInLibrary: (depotGameId: string) =>
    call<DepotGameInLibrary | null>("depot_game_in_library", { depotGameId }),
  createDepotRequest: (request: CreateRequest) =>
    call<DepotRequest>("create_depot_request", { request }),
  depotOpenRequest: (catalogKey: string) =>
    call<OpenRequest | null>("depot_open_request", { catalogKey }),
  withdrawDepotRequest: (requestId: number) => call<void>("withdraw_depot_request", { requestId }),
  pauseDownload: (downloadId: number) => call<void>("pause_download", { downloadId }),
  resumeDownload: (downloadId: number) => call<void>("resume_download", { downloadId }),
  cancelDownload: (downloadId: number) => call<void>("cancel_download", { downloadId }),
  moveDownload: (downloadId: number, isEarlier: boolean) =>
    call<void>("move_download", { downloadId, isEarlier }),
  clearDownloads: () => call<void>("clear_downloads"),
  reportUtcOffset: () => call<void>("report_utc_offset", { minutes: utcOffsetMinutes() }),
  getSetupPlan: (gameId: string) => call<SetupPlan | null>("get_setup_plan", { gameId }),
  runSetupStep: (gameId: string, stepIndex: number) =>
    call<void>("run_setup_step", { gameId, stepIndex }),
  finishSetup: (gameId: string, completed: number[], report: boolean) =>
    call<void>("finish_setup", { gameId, completed, report }),
};

/** Minutes to add to UTC for local time; JavaScript gives the opposite sign. */
function utcOffsetMinutes(): number {
  return -new Date().getTimezoneOffset();
}
