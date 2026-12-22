//! The linked Depot: link URLs, the pinned HTTPS client, API calls, and the
//! Depot's games in the library.

use std::sync::Arc;
use std::time::Duration;

use patina_core::api::Rating;
use patina_core::api::{
    ApiErrorBody, ApiErrorCode, DepotGame, DepotGameDetail, DepotSystemFile, DepotSystemFileDetail,
    MeResponse, SetupReportRequest,
};
use patina_core::chat::{
    BlockUpdate, ChatMessage, ChatPage, ChatStatus, Conversation, NewChatMessage,
};
use patina_core::feed::{
    Activity, Comment, FeedCursor, FeedPage, GameReviews, NewComment, NewPost, ReactionUpdate,
    ReviewUpdate,
};
use patina_core::game::Store;
use patina_core::groups::{
    GroupDetail, GroupEvent, GroupGameUpdate, GroupMessage, GroupMessagePage, GroupRole,
    GroupRoleUpdate, GroupSummary, GroupUpdate, NewGroupEvent, Rsvp, RsvpUpdate,
};
use patina_core::lan::{LanPeer, LanRegistration, LanTicketCheck, LanTicketGrant};
use patina_core::manifest::SetupManifest;
use patina_core::modpacks::{Modpack, ModpackSummary, NewModpack};
use patina_core::netplay::{GameInvite, NewInvite};
use patina_core::remote::{
    Device, DeviceReport, NewRemoteInstall, RemoteInstall, RemoteInstallUpdate,
};
use patina_core::requests::{CreateRequest, DepotRequest, OpenRequest};
use patina_core::saves::{SAVE_CHECKSUM_HEADER, SaveSnapshot, UploadSaveQuery};
use patina_core::social::{
    Friendship, HiddenGameUpdate, MyProfile, People, PersonProfile, PresenceReport,
    PrivacySettings, ProfileUpdate,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const API_PREFIX: &str = "/api/v1";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Downloads have no total limit, but a stalled stream fails after this.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RANGE_RETRIES: u32 = 4;
const MAX_RANGE_WAIT: Duration = Duration::from_secs(60);

pub use patina_depot_link::{
    DepotLink, is_canonical_key, is_depot_origin, percent_decode, percent_encode, sha256_hex,
};

fn link_error(error: patina_depot_link::LinkError) -> CommandError {
    match error {
        patina_depot_link::LinkError::Invalid(_) => {
            CommandError::new(ErrorCode::InvalidInput, error.to_string())
        }
        patina_depot_link::LinkError::Tls(_) => {
            CommandError::new(ErrorCode::Internal, error.to_string())
        }
    }
}

pub fn parse_link(text: &str) -> CommandResult<DepotLink> {
    patina_depot_link::parse_link(text).map_err(link_error)
}

fn pinned_tls(fingerprint: &str) -> CommandResult<rustls::ClientConfig> {
    patina_depot_link::pinned_tls(fingerprint).map_err(link_error)
}

/// TLS for a Depot connection outside reqwest: the pinned certificate, or
/// the operating system's trust store for a Depot with a public certificate.
pub fn tls_config(fingerprint: Option<&str>) -> CommandResult<rustls::ClientConfig> {
    use rustls_platform_verifier::BuilderVerifierExt;
    if let Some(fingerprint) = fingerprint {
        return pinned_tls(fingerprint);
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?
        .with_platform_verifier()
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?
        .with_no_client_auth())
}

pub(crate) fn http_client(
    fingerprint: Option<&str>,
    is_download: bool,
) -> CommandResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .user_agent(concat!("Patina/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(CONNECT_TIMEOUT)
        .https_only(true);
    builder = if is_download {
        builder.read_timeout(READ_TIMEOUT)
    } else {
        builder.timeout(REQUEST_TIMEOUT)
    };
    if let Some(fingerprint) = fingerprint {
        builder = builder.tls_backend_preconfigured(pinned_tls(fingerprint)?);
    }
    builder
        .build()
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

/// Maps a Depot error body to what the launcher can act on.
fn depot_error(status: reqwest::StatusCode, body: Option<ApiErrorBody>) -> CommandError {
    let code = match body.as_ref().map(|body| body.code) {
        Some(ApiErrorCode::Unauthorized) => ErrorCode::DepotKeyRefused,
        Some(ApiErrorCode::NotFound) => ErrorCode::NotFound,
        Some(ApiErrorCode::Forbidden | ApiErrorCode::RateLimited) => ErrorCode::DepotRefused,
        Some(ApiErrorCode::InvalidInput | ApiErrorCode::Conflict) => ErrorCode::InvalidInput,
        Some(ApiErrorCode::QuotaReached) => ErrorCode::QuotaReached,
        Some(ApiErrorCode::SharingAllowanceReached) => ErrorCode::SharingAllowanceReached,
        Some(ApiErrorCode::StorageFull) => ErrorCode::DepotStorageFull,
        Some(ApiErrorCode::Internal) | None => ErrorCode::Network,
    };
    let detail = body.map_or_else(
        || format!("the Depot answered {status}"),
        |body| body.message,
    );
    CommandError::new(code, detail)
}

#[derive(Debug, Clone)]
pub struct DepotClient {
    api: reqwest::Client,
    downloads: reqwest::Client,
    base: String,
    key: String,
}

impl DepotClient {
    pub fn new(url: &str, key: &str, fingerprint: Option<&str>) -> CommandResult<Self> {
        Ok(Self {
            api: http_client(fingerprint, false)?,
            downloads: http_client(fingerprint, true)?,
            base: format!("{}{API_PREFIX}", url.trim_end_matches('/')),
            key: key.to_owned(),
        })
    }

    async fn check(response: reqwest::Response) -> CommandResult<reqwest::Response> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let body = response.json::<ApiErrorBody>().await.ok();
        Err(depot_error(status, body))
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> CommandResult<T> {
        let response = self
            .api
            .get(format!("{}{path}", self.base))
            .bearer_auth(&self.key)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    /// Sends a request with an optional JSON body and checks the answer.
    async fn send<T: serde::Serialize + ?Sized>(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&T>,
    ) -> CommandResult<reqwest::Response> {
        let mut request = self
            .api
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(&self.key);
        if let Some(body) = body {
            request = request.json(body);
        }
        Self::check(request.send().await?).await
    }

    pub async fn my_profile(&self) -> CommandResult<MyProfile> {
        self.get_json("/social/me").await
    }

    pub async fn update_profile(&self, update: &ProfileUpdate) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/me", Some(update))
            .await
            .map(|_| ())
    }

    pub async fn update_privacy(&self, privacy: &PrivacySettings) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/privacy", Some(privacy))
            .await
            .map(|_| ())
    }

    pub async fn set_hidden_game(&self, update: &HiddenGameUpdate) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/hidden-games", Some(update))
            .await
            .map(|_| ())
    }

    pub async fn report_presence(&self, report: &PresenceReport) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/presence", Some(report))
            .await
            .map(|_| ())
    }

    pub async fn people(&self) -> CommandResult<People> {
        self.get_json("/social/people").await
    }

    pub async fn profile(&self, user_id: i64) -> CommandResult<PersonProfile> {
        self.get_json(&format!("/social/people/{user_id}")).await
    }

    pub async fn add_friend(&self, user_id: i64) -> CommandResult<Friendship> {
        let response = self
            .send::<()>(
                reqwest::Method::POST,
                &format!("/social/friends/{user_id}"),
                None,
            )
            .await?;
        Ok(response.json().await?)
    }

    pub async fn remove_friend(&self, user_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/friends/{user_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn feed(&self, before: Option<FeedCursor>) -> CommandResult<FeedPage> {
        let path = match before {
            Some(cursor) => format!(
                "/social/feed?before_time={}&before_id={}",
                cursor.created_at, cursor.id
            ),
            None => "/social/feed".to_owned(),
        };
        self.get_json(&path).await
    }

    pub async fn create_post(&self, post: &NewPost) -> CommandResult<Activity> {
        let response = self
            .send(reqwest::Method::POST, "/social/posts", Some(post))
            .await?;
        Ok(response.json().await?)
    }

    pub async fn remove_activity(&self, activity_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/activity/{activity_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn react(&self, activity_id: i64, update: &ReactionUpdate) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/social/activity/{activity_id}/reactions"),
            Some(update),
        )
        .await
        .map(|_| ())
    }

    pub async fn comments(&self, activity_id: i64) -> CommandResult<Vec<Comment>> {
        self.get_json(&format!("/social/activity/{activity_id}/comments"))
            .await
    }

    pub async fn add_comment(&self, activity_id: i64, comment: &NewComment) -> CommandResult<()> {
        self.send(
            reqwest::Method::POST,
            &format!("/social/activity/{activity_id}/comments"),
            Some(comment),
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_comment(&self, comment_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/comments/{comment_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn reviews(&self, game_key: &str) -> CommandResult<GameReviews> {
        self.get_json(&format!(
            "/social/reviews?game_key={}",
            percent_encode(game_key)
        ))
        .await
    }

    pub async fn save_review(&self, review: &ReviewUpdate) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/reviews", Some(review))
            .await
            .map(|_| ())
    }

    pub async fn report_device(&self, report: &DeviceReport) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/devices/me", Some(report))
            .await
            .map(|_| ())
    }

    pub async fn devices(&self) -> CommandResult<Vec<Device>> {
        self.get_json("/devices").await
    }

    /// Asks the Depot to send Wake-on-LAN to one of this person's PCs.
    pub async fn wake_device(&self, key_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::POST,
            &format!("/devices/{key_id}/wake"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn remote_installs(&self) -> CommandResult<Vec<RemoteInstall>> {
        self.get_json("/remote-installs").await
    }

    /// What this PC was asked to install.
    pub async fn remote_queue(&self) -> CommandResult<Vec<RemoteInstall>> {
        self.get_json("/remote-installs/queue").await
    }

    pub async fn create_remote_install(
        &self,
        request: &NewRemoteInstall,
    ) -> CommandResult<RemoteInstall> {
        let response = self
            .send(reqwest::Method::POST, "/remote-installs", Some(request))
            .await?;
        Ok(response.json().await?)
    }

    pub async fn update_remote_install(
        &self,
        install_id: i64,
        update: &RemoteInstallUpdate,
    ) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/remote-installs/{install_id}"),
            Some(update),
        )
        .await
        .map(|_| ())
    }

    pub async fn cancel_remote_install(&self, install_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/remote-installs/{install_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn modpacks(&self, game_key: &str) -> CommandResult<Vec<ModpackSummary>> {
        self.get_json(&format!("/modpacks?game_key={}", percent_encode(game_key)))
            .await
    }

    pub async fn modpack(&self, modpack_id: i64) -> CommandResult<Modpack> {
        self.get_json(&format!("/modpacks/{modpack_id}")).await
    }

    /// Publishes a modpack, or republishes over `replaces`, one of the person's own.
    pub async fn publish_modpack(
        &self,
        modpack: &NewModpack,
        replaces: Option<i64>,
    ) -> CommandResult<ModpackSummary> {
        let response = match replaces {
            Some(modpack_id) => {
                self.send(
                    reqwest::Method::PUT,
                    &format!("/modpacks/{modpack_id}"),
                    Some(modpack),
                )
                .await?
            }
            None => {
                self.send(reqwest::Method::POST, "/modpacks", Some(modpack))
                    .await?
            }
        };
        Ok(response.json().await?)
    }

    pub async fn delete_modpack(&self, modpack_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/modpacks/{modpack_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn rate_modpack(
        &self,
        modpack_id: i64,
        rating: &Rating,
    ) -> CommandResult<ModpackSummary> {
        let response = self
            .send(
                reqwest::Method::PUT,
                &format!("/modpacks/{modpack_id}/rating"),
                Some(rating),
            )
            .await?;
        Ok(response.json().await?)
    }

    pub async fn modpack_comments(&self, modpack_id: i64) -> CommandResult<Vec<Comment>> {
        self.get_json(&format!("/modpacks/{modpack_id}/comments"))
            .await
    }

    pub async fn add_modpack_comment(
        &self,
        modpack_id: i64,
        comment: &NewComment,
    ) -> CommandResult<()> {
        self.send(
            reqwest::Method::POST,
            &format!("/modpacks/{modpack_id}/comments"),
            Some(comment),
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_modpack_comment(&self, comment_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/modpacks/comments/{comment_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_review(&self, game_key: &str) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/reviews?game_key={}", percent_encode(game_key)),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn compatibility(
        &self,
        game_key: &str,
    ) -> CommandResult<patina_core::compat::GameCompatibility> {
        self.get_json(&format!(
            "/social/compatibility?game_key={}",
            percent_encode(game_key)
        ))
        .await
    }

    pub async fn save_compat_report(
        &self,
        report: &patina_core::compat::CompatReportUpdate,
    ) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/compatibility", Some(report))
            .await
            .map(|_| ())
    }

    pub async fn delete_compat_report(
        &self,
        game_key: &str,
        emulator_id: &str,
    ) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!(
                "/social/compatibility?game_key={}&emulator_id={}",
                percent_encode(game_key),
                percent_encode(emulator_id)
            ),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn chat_status(&self) -> CommandResult<ChatStatus> {
        self.get_json("/chat/status").await
    }

    pub async fn conversations(&self) -> CommandResult<Vec<Conversation>> {
        self.get_json("/chat/conversations").await
    }

    pub async fn conversation(
        &self,
        user_id: i64,
        before_id: Option<i64>,
    ) -> CommandResult<ChatPage> {
        let path = match before_id {
            Some(before_id) => format!("/chat/conversations/{user_id}?before_id={before_id}"),
            None => format!("/chat/conversations/{user_id}"),
        };
        self.get_json(&path).await
    }

    pub async fn send_message(
        &self,
        user_id: i64,
        message: &NewChatMessage,
    ) -> CommandResult<ChatMessage> {
        let response = self
            .send(
                reqwest::Method::POST,
                &format!("/chat/conversations/{user_id}"),
                Some(message),
            )
            .await?;
        Ok(response.json().await?)
    }

    pub async fn mark_conversation_read(&self, user_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::PUT,
            &format!("/chat/conversations/{user_id}/read"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_message(&self, message_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/chat/messages/{message_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn report_message(&self, message_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::POST,
            &format!("/chat/messages/{message_id}/report"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn set_blocked(&self, user_id: i64, is_blocked: bool) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/chat/blocks/{user_id}"),
            Some(&BlockUpdate { is_blocked }),
        )
        .await
        .map(|_| ())
    }

    pub async fn groups(&self) -> CommandResult<Vec<GroupSummary>> {
        self.get_json("/social/groups").await
    }

    pub async fn group(&self, group_id: i64) -> CommandResult<GroupDetail> {
        self.get_json(&format!("/social/groups/{group_id}")).await
    }

    pub async fn create_group(&self, update: &GroupUpdate) -> CommandResult<GroupSummary> {
        let response = self
            .send(reqwest::Method::POST, "/social/groups", Some(update))
            .await?;
        Ok(response.json().await?)
    }

    pub async fn update_group(&self, group_id: i64, update: &GroupUpdate) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/social/groups/{group_id}"),
            Some(update),
        )
        .await
        .map(|_| ())
    }

    /// A bodiless call on a group path: delete, join, invite, leave.
    async fn group_call(&self, method: reqwest::Method, path: &str) -> CommandResult<()> {
        self.send::<()>(method, &format!("/social/groups/{path}"), None)
            .await
            .map(|_| ())
    }

    pub async fn delete_group(&self, group_id: i64) -> CommandResult<()> {
        self.group_call(reqwest::Method::DELETE, &group_id.to_string())
            .await
    }

    pub async fn join_group(&self, group_id: i64) -> CommandResult<()> {
        self.group_call(reqwest::Method::POST, &format!("{group_id}/join"))
            .await
    }

    pub async fn invite_to_group(&self, group_id: i64, user_id: i64) -> CommandResult<()> {
        self.group_call(
            reqwest::Method::POST,
            &format!("{group_id}/invites/{user_id}"),
        )
        .await
    }

    pub async fn cancel_group_invite(&self, group_id: i64, user_id: i64) -> CommandResult<()> {
        self.group_call(
            reqwest::Method::DELETE,
            &format!("{group_id}/invites/{user_id}"),
        )
        .await
    }

    pub async fn remove_group_member(&self, group_id: i64, user_id: i64) -> CommandResult<()> {
        self.group_call(
            reqwest::Method::DELETE,
            &format!("{group_id}/members/{user_id}"),
        )
        .await
    }

    pub async fn set_group_role(
        &self,
        group_id: i64,
        user_id: i64,
        role: GroupRole,
    ) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/social/groups/{group_id}/members/{user_id}/role"),
            Some(&GroupRoleUpdate { role }),
        )
        .await
        .map(|_| ())
    }

    pub async fn update_group_game(
        &self,
        group_id: i64,
        update: &GroupGameUpdate,
    ) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/social/groups/{group_id}/games"),
            Some(update),
        )
        .await
        .map(|_| ())
    }

    pub async fn group_messages(
        &self,
        group_id: i64,
        before_id: Option<i64>,
    ) -> CommandResult<GroupMessagePage> {
        let path = match before_id {
            Some(before_id) => format!("/social/groups/{group_id}/messages?before_id={before_id}"),
            None => format!("/social/groups/{group_id}/messages"),
        };
        self.get_json(&path).await
    }

    pub async fn send_group_message(
        &self,
        group_id: i64,
        message: &NewChatMessage,
    ) -> CommandResult<GroupMessage> {
        let response = self
            .send(
                reqwest::Method::POST,
                &format!("/social/groups/{group_id}/messages"),
                Some(message),
            )
            .await?;
        Ok(response.json().await?)
    }

    pub async fn mark_group_read(&self, group_id: i64) -> CommandResult<()> {
        self.group_call(reqwest::Method::PUT, &format!("{group_id}/read"))
            .await
    }

    pub async fn delete_group_message(&self, group_id: i64, message_id: i64) -> CommandResult<()> {
        self.group_call(
            reqwest::Method::DELETE,
            &format!("{group_id}/messages/{message_id}"),
        )
        .await
    }

    pub async fn report_progress(
        &self,
        report: &patina_core::progress::ProgressReport,
    ) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/progress", Some(report))
            .await
            .map(|_| ())
    }

    pub async fn group_leaderboard(
        &self,
        group_id: i64,
        metric: patina_core::progress::LeaderboardMetric,
        period: patina_core::progress::LeaderboardPeriod,
    ) -> CommandResult<patina_core::progress::Leaderboard> {
        self.get_json(&format!(
            "/social/groups/{group_id}/leaderboard?metric={}&period={}",
            metric_name(metric),
            period_name(period)
        ))
        .await
    }

    pub async fn game_leaderboard(
        &self,
        game_key: &str,
        metric: patina_core::progress::LeaderboardMetric,
        period: patina_core::progress::LeaderboardPeriod,
    ) -> CommandResult<patina_core::progress::Leaderboard> {
        self.get_json(&format!(
            "/social/leaderboard?game_key={}&metric={}&period={}",
            percent_encode(game_key),
            metric_name(metric),
            period_name(period)
        ))
        .await
    }

    pub async fn challenges(&self) -> CommandResult<Vec<patina_core::challenges::Challenge>> {
        self.get_json("/social/challenges").await
    }

    pub async fn create_challenge(
        &self,
        group_id: i64,
        challenge: &patina_core::challenges::NewChallenge,
    ) -> CommandResult<()> {
        self.send(
            reqwest::Method::POST,
            &format!("/social/groups/{group_id}/challenges"),
            Some(challenge),
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_challenge(&self, challenge_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/challenges/{challenge_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn personal_recap(
        &self,
        year: i32,
    ) -> CommandResult<patina_core::recap::PersonalRecap> {
        self.get_json(&format!("/social/recap?year={year}")).await
    }

    pub async fn depot_recap(&self, year: i32) -> CommandResult<patina_core::recap::DepotRecap> {
        self.get_json(&format!("/social/depot-recap?year={year}"))
            .await
    }

    pub async fn public_link(&self) -> CommandResult<patina_core::social::PublicLinkStatus> {
        self.get_json("/social/public-link").await
    }

    /// A new public page link, as a full URL; the old link stops working.
    pub async fn new_public_link(&self) -> CommandResult<String> {
        let response = self
            .send::<()>(reqwest::Method::PUT, "/social/public-link", None)
            .await?;
        let link: patina_core::social::PublicLink = response.json().await?;
        let origin = self.base.strip_suffix(API_PREFIX).unwrap_or(&self.base);
        Ok(format!("{origin}{}", link.path))
    }

    pub async fn turn_off_public_link(&self) -> CommandResult<()> {
        self.send::<()>(reqwest::Method::DELETE, "/social/public-link", None)
            .await
            .map(|_| ())
    }

    pub async fn upcoming_events(&self) -> CommandResult<Vec<GroupEvent>> {
        self.get_json("/social/events").await
    }

    pub async fn group_events(&self, group_id: i64) -> CommandResult<Vec<GroupEvent>> {
        self.get_json(&format!("/social/groups/{group_id}/events"))
            .await
    }

    pub async fn create_event(&self, group_id: i64, event: &NewGroupEvent) -> CommandResult<()> {
        self.send(
            reqwest::Method::POST,
            &format!("/social/groups/{group_id}/events"),
            Some(event),
        )
        .await
        .map(|_| ())
    }

    pub async fn update_event(&self, event_id: i64, event: &NewGroupEvent) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/social/events/{event_id}"),
            Some(event),
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_event(&self, event_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/events/{event_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn answer_event(&self, event_id: i64, rsvp: Option<Rsvp>) -> CommandResult<()> {
        self.send(
            reqwest::Method::PUT,
            &format!("/social/events/{event_id}/rsvp"),
            Some(&RsvpUpdate { rsvp }),
        )
        .await
        .map(|_| ())
    }

    pub async fn invites(&self) -> CommandResult<Vec<GameInvite>> {
        self.get_json("/social/invites").await
    }

    pub async fn send_invite(&self, invite: &NewInvite) -> CommandResult<()> {
        self.send(reqwest::Method::POST, "/social/invites", Some(invite))
            .await
            .map(|_| ())
    }

    pub async fn close_invite(&self, invite_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/social/invites/{invite_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn me(&self) -> CommandResult<MeResponse> {
        self.get_json("/me").await
    }

    pub async fn games(&self) -> CommandResult<Vec<DepotGame>> {
        self.get_json("/games").await
    }

    pub async fn game(&self, game_id: &str) -> CommandResult<DepotGameDetail> {
        if !is_canonical_key(game_id) {
            return Err(CommandError::not_found("Depot game"));
        }
        self.get_json(&format!("/games/{game_id}")).await
    }

    /// The tracks of a Depot game's soundtrack folder, newest build.
    pub async fn soundtrack(
        &self,
        game_id: &str,
    ) -> CommandResult<patina_core::soundtrack::DepotSoundtrack> {
        if !is_canonical_key(game_id) {
            return Err(CommandError::not_found("Depot game"));
        }
        self.get_json(&format!("/games/{game_id}/soundtrack")).await
    }

    /// One build of a game, for installing an older version.
    pub async fn game_build(
        &self,
        game_id: &str,
        build_id: &str,
    ) -> CommandResult<DepotGameDetail> {
        if !is_canonical_key(game_id) || !is_canonical_key(build_id) {
            return Err(CommandError::not_found("Depot build"));
        }
        self.get_json(&format!("/games/{game_id}?build={build_id}"))
            .await
    }

    pub async fn system_files(&self) -> CommandResult<Vec<DepotSystemFile>> {
        self.get_json("/system-files").await
    }

    pub async fn system_file(&self, system_file_id: &str) -> CommandResult<DepotSystemFileDetail> {
        if !is_canonical_key(system_file_id) {
            return Err(CommandError::not_found("Depot system file"));
        }
        self.get_json(&format!("/system-files/{system_file_id}"))
            .await
    }

    /// Downloads one system file from the start: they are small enough not
    /// to need resuming.
    pub async fn system_file_data(
        &self,
        system_file_id: &str,
        path: &str,
    ) -> CommandResult<reqwest::Response> {
        if !is_canonical_key(system_file_id) {
            return Err(CommandError::not_found("Depot system file"));
        }
        let request = self
            .downloads
            .get(format!(
                "{}/system-files/{system_file_id}/file?path={}",
                self.base,
                percent_encode(path)
            ))
            .bearer_auth(&self.key);
        Self::check(request.send().await?).await
    }

    /// Starts a file download at `from_byte`, to resume a partial file.
    /// `build` pins the build the download started from, so a newer build
    /// arriving meanwhile never mixes files; older Depots send none.
    pub async fn file(
        &self,
        game_id: &str,
        build: Option<&str>,
        path: &str,
        from_byte: u64,
    ) -> CommandResult<reqwest::Response> {
        let mut url = format!(
            "{}/games/{game_id}/file?path={}",
            self.base,
            percent_encode(path)
        );
        if let Some(build) = build {
            if !is_canonical_key(build) {
                return Err(CommandError::not_found("Depot build"));
            }
            url.push_str(&format!("&build={build}"));
        }
        let mut request = self.downloads.get(url).bearer_auth(&self.key);
        if from_byte > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={from_byte}-"));
        }
        Self::check(request.send().await?).await
    }

    fn file_url(
        &self,
        kind: &str,
        game_id: &str,
        build: Option<&str>,
        path: &str,
    ) -> CommandResult<String> {
        let mut url = format!(
            "{}/games/{game_id}/{kind}?path={}",
            self.base,
            percent_encode(path)
        );
        if let Some(build) = build {
            if !is_canonical_key(build) {
                return Err(CommandError::not_found("Depot build"));
            }
            url.push_str(&format!("&build={build}"));
        }
        Ok(url)
    }

    /// A large file's chunks, or `None` when the Depot has none for it.
    pub async fn file_chunks(
        &self,
        game_id: &str,
        build: Option<&str>,
        path: &str,
    ) -> CommandResult<Option<patina_core::chunks::FileChunks>> {
        let url = self.file_url("chunks", game_id, build, path)?;
        let response = self.api.get(url).bearer_auth(&self.key).send().await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(Self::check(response).await?.json().await?))
    }

    /// `length` bytes of a file from `start`. A delta asks for many ranges,
    /// so it waits out the Depot's request budget a few times.
    pub async fn file_range(
        &self,
        game_id: &str,
        build: Option<&str>,
        path: &str,
        start: u64,
        length: u64,
    ) -> CommandResult<reqwest::Response> {
        let url = self.file_url("file", game_id, build, path)?;
        let end = start + length.saturating_sub(1);
        for _ in 0..RANGE_RETRIES {
            let response = self
                .downloads
                .get(&url)
                .bearer_auth(&self.key)
                .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
                .send()
                .await?;
            if response.status() != reqwest::StatusCode::TOO_MANY_REQUESTS {
                let response = Self::check(response).await?;
                if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                    return Err(CommandError::new(
                        ErrorCode::Network,
                        "the Depot did not send a range",
                    ));
                }
                return Ok(response);
            }
            let wait = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(MAX_RANGE_WAIT.as_secs())
                .min(MAX_RANGE_WAIT.as_secs());
            tokio::time::sleep(Duration::from_secs(wait.max(1))).await;
        }
        Err(CommandError::new(
            ErrorCode::DepotRefused,
            "the Depot asked to slow down",
        ))
    }

    /// The requests this person follows, latest change first.
    pub async fn requests(&self) -> CommandResult<Vec<DepotRequest>> {
        self.get_json("/requests").await
    }

    /// Asks the owner for a game or system file, or joins the open request
    /// for the same thing.
    pub async fn create_request(&self, request: &CreateRequest) -> CommandResult<DepotRequest> {
        let response = self
            .api
            .post(format!("{}/requests", self.base))
            .bearer_auth(&self.key)
            .json(request)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    /// The open request for a catalog game, so Discover offers Notify me.
    pub async fn open_request(&self, catalog_key: &str) -> CommandResult<Option<OpenRequest>> {
        self.get_json(&format!(
            "/requests/open?catalog_key={}",
            percent_encode(catalog_key)
        ))
        .await
    }

    pub async fn withdraw_request(&self, request_id: i64) -> CommandResult<()> {
        let response = self
            .api
            .delete(format!("{}/requests/{request_id}", self.base))
            .bearer_auth(&self.key)
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }

    /// Tells the Depot this launcher shares builds on its network.
    pub async fn register_lan(&self, registration: &LanRegistration) -> CommandResult<()> {
        let response = self
            .api
            .put(format!("{}/lan/peer", self.base))
            .bearer_auth(&self.key)
            .json(registration)
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }

    pub async fn unregister_lan(&self) -> CommandResult<()> {
        let response = self
            .api
            .delete(format!("{}/lan/peer", self.base))
            .bearer_auth(&self.key)
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }

    /// Launchers on the network that have this build and let this person
    /// download it.
    pub async fn lan_peers(&self, build_id: &str) -> CommandResult<Vec<LanPeer>> {
        if !is_canonical_key(build_id) {
            return Err(CommandError::not_found("Depot build"));
        }
        self.get_json(&format!("/lan/peers?build_id={build_id}"))
            .await
    }

    /// Asks the Depot whether a downloader's ticket is good for this launcher.
    pub async fn check_lan_ticket(&self, ticket: &str) -> CommandResult<LanTicketGrant> {
        let response = self
            .api
            .post(format!("{}/lan/tickets/check", self.base))
            .bearer_auth(&self.key)
            .json(&LanTicketCheck {
                ticket: ticket.to_owned(),
            })
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    /// This person's snapshots of a game's saves, newest first.
    pub async fn save_snapshots(&self, game_key: &str) -> CommandResult<Vec<SaveSnapshot>> {
        self.get_json(&format!("/saves?game_key={}", percent_encode(game_key)))
            .await
    }

    /// Uploads a snapshot archive with its details and SHA-256.
    pub async fn upload_save(
        &self,
        archive: &std::path::Path,
        details: &UploadSaveQuery,
        checksum: &str,
    ) -> CommandResult<SaveSnapshot> {
        let body = tokio::fs::read(archive).await?;
        let response = self
            .downloads
            .post(format!("{}/saves", self.base))
            .query(details)
            .bearer_auth(&self.key)
            .header(SAVE_CHECKSUM_HEADER, checksum)
            .body(body)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    pub async fn together_minutes(
        &self,
    ) -> CommandResult<patina_core::progression::TogetherMinutes> {
        self.get_json("/social/progression/together").await
    }

    pub async fn save_progression(
        &self,
        summary: &patina_core::progression::ProgressionSummary,
    ) -> CommandResult<()> {
        self.send(reqwest::Method::PUT, "/social/progression", Some(summary))
            .await
            .map(|_| ())
    }

    pub async fn game_performance(
        &self,
        game_key: &str,
    ) -> CommandResult<patina_core::performance::GamePerformance> {
        self.get_json(&format!(
            "/social/performance?game_key={}",
            percent_encode(game_key)
        ))
        .await
    }

    pub async fn share_performance_report(
        &self,
        report: &patina_core::performance::NewPerformanceReport,
    ) -> CommandResult<()> {
        self.send(reqwest::Method::POST, "/social/performance", Some(report))
            .await
            .map(|_| ())
    }

    /// Shader caches that fit this computer (`docs/provider-api.md`).
    pub async fn shader_caches(
        &self,
        query: &patina_core::emulator_data::ShaderCacheQuery,
    ) -> CommandResult<Vec<patina_core::emulator_data::ShaderCache>> {
        let response = self
            .api
            .get(format!("{}/shader-caches", self.base))
            .query(query)
            .bearer_auth(&self.key)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    /// Streams a cache archive from disk to the Depot.
    pub async fn upload_shader_cache(
        &self,
        archive: &std::path::Path,
        details: &patina_core::emulator_data::ShaderCacheUpload,
        checksum: &str,
    ) -> CommandResult<patina_core::emulator_data::ShaderCache> {
        let file = tokio::fs::File::open(archive).await?;
        let size = file.metadata().await?.len();
        let response = self
            .downloads
            .post(format!("{}/shader-caches", self.base))
            .query(details)
            .bearer_auth(&self.key)
            .header(
                patina_core::emulator_data::SHADER_CACHE_CHECKSUM_HEADER,
                checksum,
            )
            .header(reqwest::header::CONTENT_LENGTH, size)
            .body(reqwest::Body::from(file))
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    /// Streams a cache archive to `destination`, at most `max_bytes`.
    pub async fn download_shader_cache(
        &self,
        cache_id: i64,
        destination: &std::path::Path,
        max_bytes: u64,
    ) -> CommandResult<()> {
        self.download_capped(
            &format!("/shader-caches/{cache_id}/file"),
            destination,
            max_bytes,
        )
        .await
        .map(|_| ())
    }

    /// Save states sent to or by this person.
    pub async fn save_states(
        &self,
    ) -> CommandResult<Vec<patina_core::save_states::SharedSaveState>> {
        self.get_json("/save-states").await
    }

    pub async fn send_save_state(
        &self,
        file: &std::path::Path,
        details: &patina_core::save_states::SaveStateUpload,
        checksum: &str,
    ) -> CommandResult<patina_core::save_states::SharedSaveState> {
        let opened = tokio::fs::File::open(file).await?;
        let size = opened.metadata().await?.len();
        let response = self
            .downloads
            .post(format!("{}/save-states", self.base))
            .query(details)
            .bearer_auth(&self.key)
            .header(
                patina_core::emulator_data::SHADER_CACHE_CHECKSUM_HEADER,
                checksum,
            )
            .header(reqwest::header::CONTENT_LENGTH, size)
            .body(reqwest::Body::from(opened))
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    pub async fn download_save_state(
        &self,
        state_id: i64,
        destination: &std::path::Path,
        max_bytes: u64,
    ) -> CommandResult<()> {
        self.download_capped(
            &format!("/save-states/{state_id}/file"),
            destination,
            max_bytes,
        )
        .await
        .map(|_| ())
    }

    /// The services the Depot's owner set keys for.
    pub async fn sources(&self) -> CommandResult<patina_core::sources::DepotSources> {
        self.get_json("/sources").await
    }

    /// Asks an outside service through the Depot, with its owner's key.
    pub async fn lookup(
        &self,
        request: &patina_core::sources::SourceRequest,
    ) -> CommandResult<patina_core::sources::SourceAnswer> {
        let response = self
            .send(reqwest::Method::POST, "/sources/lookup", Some(request))
            .await?;
        Ok(response.json().await?)
    }

    /// Price history from the Depot's IsThereAnyDeal key.
    pub async fn prices(
        &self,
        query: &patina_core::prices::PriceQuery,
    ) -> CommandResult<patina_core::prices::PriceHistory> {
        let mut path = format!("/prices?country={}", percent_encode(&query.country));
        if let Some(app_id) = query.steam_app_id {
            path.push_str(&format!("&steam_app_id={app_id}"));
        }
        if let Some(title) = &query.title {
            path.push_str(&format!("&title={}", percent_encode(title)));
        }
        self.get_json(&path).await
    }

    /// Box art, scans and manuals ScreenScraper has for a ROM.
    pub async fn scans(
        &self,
        query: &patina_core::scans::ScanQuery,
    ) -> CommandResult<patina_core::scans::ScanLookup> {
        // The query names the platform as serde does.
        let platform = serde_json::to_value(query.platform).unwrap_or_default();
        let mut path = format!(
            "/scans?platform={}&rom_crc32={}&size_bytes={}&file_name={}",
            percent_encode(platform.as_str().unwrap_or_default()),
            percent_encode(&query.rom_crc32),
            query.size_bytes,
            percent_encode(&query.file_name)
        );
        if let Some(serial) = &query.serial {
            path.push_str(&format!("&serial={}", percent_encode(serial)));
        }
        self.get_json(&path).await
    }

    /// Streams a scan to `destination`; returns its published BLAKE3 sum.
    pub async fn download_scan(
        &self,
        media_id: i64,
        destination: &std::path::Path,
        max_bytes: u64,
    ) -> CommandResult<Option<String>> {
        self.download_capped(
            &format!("/scans/media/{media_id}/file"),
            destination,
            max_bytes,
        )
        .await
    }

    pub async fn delete_save_state(&self, state_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/save-states/{state_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    /// Streams a Depot file to `destination`, refusing more than `max_bytes`.
    /// Returns the BLAKE3 sum the Depot published, when it sent one.
    async fn download_capped(
        &self,
        path: &str,
        destination: &std::path::Path,
        max_bytes: u64,
    ) -> CommandResult<Option<String>> {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;

        let response = self
            .downloads
            .get(format!("{}{path}", self.base))
            .bearer_auth(&self.key)
            .send()
            .await?;
        let response = Self::check(response).await?;
        let too_large = || CommandError::new(ErrorCode::InvalidInput, "the file is too large");
        let checksum = response
            .headers()
            .get(patina_core::emulator_data::SHADER_CACHE_CHECKSUM_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        if response
            .content_length()
            .is_some_and(|length| length > max_bytes)
        {
            return Err(too_large());
        }
        let mut file = tokio::fs::File::create(destination).await?;
        let mut received: u64 = 0;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            received += chunk.len() as u64;
            if received > max_bytes {
                return Err(too_large());
            }
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(checksum)
    }

    pub async fn delete_shader_cache(&self, cache_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/shader-caches/{cache_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn emulator_configs(
        &self,
        emulator_id: &str,
        serial: &str,
    ) -> CommandResult<Vec<patina_core::emulator_data::EmulatorConfig>> {
        self.get_json(&format!(
            "/emulator-configs?emulator_id={}&serial={}",
            percent_encode(emulator_id),
            percent_encode(serial)
        ))
        .await
    }

    pub async fn share_emulator_config(
        &self,
        config: &patina_core::emulator_data::NewEmulatorConfig,
    ) -> CommandResult<patina_core::emulator_data::EmulatorConfig> {
        let response = self
            .send(reqwest::Method::POST, "/emulator-configs", Some(config))
            .await?;
        Ok(response.json().await?)
    }

    pub async fn update_emulator_config(
        &self,
        config_id: i64,
        config: &patina_core::emulator_data::NewEmulatorConfig,
    ) -> CommandResult<patina_core::emulator_data::EmulatorConfig> {
        let response = self
            .send(
                reqwest::Method::PUT,
                &format!("/emulator-configs/{config_id}"),
                Some(config),
            )
            .await?;
        Ok(response.json().await?)
    }

    pub async fn delete_emulator_config(&self, config_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/emulator-configs/{config_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn controller_layouts(
        &self,
        game_key: &str,
    ) -> CommandResult<Vec<patina_core::controller::SharedLayout>> {
        self.get_json(&format!(
            "/controller-layouts?game_key={}",
            percent_encode(game_key)
        ))
        .await
    }

    pub async fn share_controller_layout(
        &self,
        layout: &patina_core::controller::NewSharedLayout,
    ) -> CommandResult<patina_core::controller::SharedLayout> {
        let response = self
            .send(reqwest::Method::POST, "/controller-layouts", Some(layout))
            .await?;
        Ok(response.json().await?)
    }

    pub async fn delete_controller_layout(&self, layout_id: i64) -> CommandResult<()> {
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/controller-layouts/{layout_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn rate_controller_layout(
        &self,
        layout_id: i64,
        rating: &Rating,
    ) -> CommandResult<patina_core::controller::SharedLayout> {
        let response = self
            .send(
                reqwest::Method::PUT,
                &format!("/controller-layouts/{layout_id}/rating"),
                Some(rating),
            )
            .await?;
        Ok(response.json().await?)
    }

    pub async fn rate_emulator_config(
        &self,
        config_id: i64,
        rating: &Rating,
    ) -> CommandResult<patina_core::emulator_data::EmulatorConfig> {
        let response = self
            .send(
                reqwest::Method::PUT,
                &format!("/emulator-configs/{config_id}/rating"),
                Some(rating),
            )
            .await?;
        Ok(response.json().await?)
    }

    /// This person's screenshots of a game on the Depot, newest first.
    pub async fn screenshots(
        &self,
        game_key: &str,
    ) -> CommandResult<Vec<patina_core::screenshots::DepotScreenshot>> {
        self.get_json(&format!(
            "/screenshots?game_key={}",
            percent_encode(game_key)
        ))
        .await
    }

    pub async fn upload_screenshot(
        &self,
        bytes: Vec<u8>,
        details: &patina_core::screenshots::UploadScreenshotQuery,
        checksum: &str,
    ) -> CommandResult<patina_core::screenshots::DepotScreenshot> {
        let response = self
            .downloads
            .post(format!("{}/screenshots", self.base))
            .query(details)
            .bearer_auth(&self.key)
            .header(
                patina_core::screenshots::SCREENSHOT_CHECKSUM_HEADER,
                checksum,
            )
            .body(bytes)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    pub async fn screenshot_file(&self, screenshot_id: &str) -> CommandResult<Vec<u8>> {
        if !is_canonical_key(screenshot_id) {
            return Err(CommandError::not_found("screenshot"));
        }
        let response = self
            .downloads
            .get(format!("{}/screenshots/{screenshot_id}/file", self.base))
            .bearer_auth(&self.key)
            .send()
            .await?;
        let response = Self::check(response).await?;
        if response
            .content_length()
            .is_some_and(|length| length > patina_core::screenshots::MAX_SCREENSHOT_BYTES)
        {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the screenshot is too large",
            ));
        }
        Ok(response.bytes().await?.to_vec())
    }

    pub async fn delete_screenshot(&self, screenshot_id: &str) -> CommandResult<()> {
        if !is_canonical_key(screenshot_id) {
            return Err(CommandError::not_found("screenshot"));
        }
        self.send::<()>(
            reqwest::Method::DELETE,
            &format!("/screenshots/{screenshot_id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    /// A snapshot archive and the checksum the Depot recorded for it.
    pub async fn save_archive(&self, snapshot_id: &str) -> CommandResult<(Vec<u8>, String)> {
        if !is_canonical_key(snapshot_id) {
            return Err(CommandError::not_found("save snapshot"));
        }
        let response = self
            .downloads
            .get(format!("{}/saves/{snapshot_id}/file", self.base))
            .bearer_auth(&self.key)
            .send()
            .await?;
        let response = Self::check(response).await?;
        let checksum = response
            .headers()
            .get(SAVE_CHECKSUM_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| {
                CommandError::new(ErrorCode::ChecksumMismatch, "the snapshot has no checksum")
            })?;
        if response
            .content_length()
            .is_some_and(|length| length > patina_core::saves::MAX_SAVE_SNAPSHOT_BYTES)
        {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the snapshot is too large",
            ));
        }
        let bytes = response.bytes().await?;
        Ok((bytes.to_vec(), checksum))
    }

    pub async fn submit_setup_report(
        &self,
        game_id: &str,
        setup: SetupManifest,
    ) -> CommandResult<()> {
        let response = self
            .api
            .post(format!("{}/games/{game_id}/setup-reports", self.base))
            .bearer_auth(&self.key)
            .json(&SetupReportRequest { setup })
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }
}

/// What the UI shows about the profile's Depot.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DepotStatus {
    pub is_linked: bool,
    pub url: Option<String>,
    pub depot_name: Option<String>,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub is_pinned: bool,
    #[ts(type = "number | null")]
    pub synced_at: Option<i64>,
}

pub struct LinkRow {
    pub url: String,
    pub fingerprint: Option<String>,
}

fn metric_name(metric: patina_core::progress::LeaderboardMetric) -> &'static str {
    use patina_core::progress::LeaderboardMetric;
    match metric {
        LeaderboardMetric::Playtime => "playtime",
        LeaderboardMetric::Achievements => "achievements",
        LeaderboardMetric::RetroPoints => "retro_points",
    }
}

fn period_name(period: patina_core::progress::LeaderboardPeriod) -> &'static str {
    use patina_core::progress::LeaderboardPeriod;
    match period {
        LeaderboardPeriod::Week => "week",
        LeaderboardPeriod::Month => "month",
        LeaderboardPeriod::All => "all",
    }
}

pub async fn status(pool: &SqlitePool, profile_id: &str) -> CommandResult<DepotStatus> {
    let row = sqlx::query!(
        "SELECT url, fingerprint, username, display_name, depot_name, synced_at FROM depot_links WHERE profile_id = ?",
        profile_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some(row) => DepotStatus {
            is_linked: true,
            is_pinned: row.fingerprint.is_some(),
            url: Some(row.url),
            depot_name: Some(row.depot_name),
            username: Some(row.username),
            display_name: Some(row.display_name),
            synced_at: row.synced_at,
        },
        None => DepotStatus {
            is_linked: false,
            url: None,
            depot_name: None,
            username: None,
            display_name: None,
            is_pinned: false,
            synced_at: None,
        },
    })
}

/// The active profile's Depot client, with its key from the keyring.
pub async fn client(state: &AppState) -> CommandResult<DepotClient> {
    client_for(&state.pool, &state.profile_id()).await
}

/// Where the linked Depot is and how to reach it.
pub struct LinkDetails {
    pub url: String,
    pub key: String,
    pub fingerprint: Option<String>,
}

impl std::fmt::Debug for LinkDetails {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key.
        formatter
            .debug_struct("LinkDetails")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

pub async fn link_details(pool: &SqlitePool, profile_id: &str) -> CommandResult<LinkDetails> {
    let row = sqlx::query_as!(
        LinkRow,
        "SELECT url, fingerprint FROM depot_links WHERE profile_id = ?",
        profile_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| CommandError::new(ErrorCode::NotLinked, "no Depot linked"))?;
    let profile = profile_id.to_owned();
    let key = tokio::task::spawn_blocking(move || crate::secrets::depot_key(&profile))
        .await??
        .ok_or_else(|| CommandError::new(ErrorCode::NotLinked, "the Depot key is missing"))?;
    Ok(LinkDetails {
        url: row.url,
        key,
        fingerprint: row.fingerprint,
    })
}

pub async fn client_for(pool: &SqlitePool, profile_id: &str) -> CommandResult<DepotClient> {
    let link = link_details(pool, profile_id).await?;
    DepotClient::new(&link.url, &link.key, link.fingerprint.as_deref())
}

/// A client for the linked Depot that answered. When the Depot does not
/// answer and its certificate is pinned, looks for it on the local network
/// (it may have a new address) and saves the address that answers. The
/// pinned certificate still decides whether that machine is the Depot.
pub async fn reachable_client_for(
    pool: &SqlitePool,
    profile_id: &str,
) -> CommandResult<DepotClient> {
    let client = client_for(pool, profile_id).await?;
    let error = match client.me().await {
        Ok(_) => return Ok(client),
        Err(error) if error.code == ErrorCode::Network => error,
        Err(error) => return Err(error),
    };
    let fingerprint = sqlx::query_scalar!(
        "SELECT fingerprint FROM depot_links WHERE profile_id = ?",
        profile_id
    )
    .fetch_optional(pool)
    .await?
    .flatten();
    let Some(fingerprint) = fingerprint else {
        return Err(error);
    };
    let wanted = fingerprint.clone();
    let Some(url) = tokio::task::spawn_blocking(move || crate::lan::find_depot(&wanted)).await?
    else {
        return Err(error);
    };
    let profile = profile_id.to_owned();
    let key = tokio::task::spawn_blocking(move || crate::secrets::depot_key(&profile))
        .await??
        .ok_or_else(|| CommandError::new(ErrorCode::NotLinked, "the Depot key is missing"))?;
    let moved = DepotClient::new(&url, &key, Some(&fingerprint))?;
    moved.me().await?;
    sqlx::query!(
        "UPDATE depot_links SET url = ? WHERE profile_id = ?",
        url,
        profile_id
    )
    .execute(pool)
    .await?;
    tracing::info!(%url, "found the Depot at a new address");
    Ok(moved)
}

/// Checks the link against the Depot, then saves it. The key goes to the
/// keyring; nothing is saved when the Depot refuses it.
pub async fn link(state: &AppState, text: &str) -> CommandResult<DepotStatus> {
    link_with(state, parse_link(text)?).await
}

/// Checks the key against the Depot, then keeps it in the OS keychain.
pub async fn link_with(state: &AppState, link: DepotLink) -> CommandResult<DepotStatus> {
    let client = DepotClient::new(&link.url, &link.key, link.fingerprint.as_deref())?;
    let me = client.me().await?;
    let profile_id = state.profile_id();
    let profile = profile_id.clone();
    let key = link.key.clone();
    tokio::task::spawn_blocking(move || crate::secrets::set_depot_key(&profile, &key)).await??;
    save_link(&state.pool, &profile_id, &link, &me).await?;
    status(&state.pool, &profile_id).await
}

pub async fn save_link(
    pool: &SqlitePool,
    profile_id: &str,
    link: &DepotLink,
    me: &MeResponse,
) -> CommandResult<()> {
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO depot_links (profile_id, url, fingerprint, username, display_name, depot_name, linked_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (profile_id) DO UPDATE SET url = excluded.url, fingerprint = excluded.fingerprint,
             username = excluded.username, display_name = excluded.display_name,
             depot_name = excluded.depot_name, linked_at = excluded.linked_at, synced_at = NULL",
        profile_id,
        link.url,
        link.fingerprint,
        me.username,
        me.display_name,
        me.depot_name,
        now
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn unlink(state: &AppState) -> CommandResult<()> {
    let profile_id = state.profile_id();
    sqlx::query!("DELETE FROM depot_links WHERE profile_id = ?", profile_id)
        .execute(&state.pool)
        .await?;
    let profile = profile_id.clone();
    tokio::task::spawn_blocking(move || crate::secrets::delete_depot_key(&profile)).await??;
    remove_remote_games(&state.pool, &[]).await?;
    Ok(())
}

/// Fetches the Depot's games and lists those not installed in the library.
pub async fn sync_catalog(state: &AppState) -> CommandResult<usize> {
    let client = reachable_client_for(&state.pool, &state.profile_id()).await?;
    let games = client.games().await?;
    let mut ids = Vec::with_capacity(games.len());
    for game in &games {
        crate::library::add_remote_game(
            &state.pool,
            Store::Depot,
            &game.id,
            &game.title,
            game.platform,
            Some(game.size_bytes),
            game.version.as_deref(),
        )
        .await?;
        ids.push(game.id.clone());
    }
    remove_remote_games(&state.pool, &ids).await?;
    let profile_id = state.profile_id();
    let fresh_updates = crate::updates::refresh(&state.pool, &profile_id, &games).await?;
    announce_updates(state, &games, &fresh_updates).await;
    let settings = crate::db::load_settings(&state.pool).await?;
    if settings.predownload_updates {
        for depot_game_id in fresh_updates {
            predownload(state, &depot_game_id).await;
        }
    }
    let now = now_seconds();
    sqlx::query!(
        "UPDATE depot_links SET synced_at = ? WHERE profile_id = ?",
        now,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    Ok(games.len())
}

/// Adds a notification for each update that appeared at this sync.
async fn announce_updates(state: &AppState, games: &[DepotGame], fresh_updates: &[String]) {
    let store = Store::Depot.id();
    let profile_id = state.profile_id();
    for depot_game_id in fresh_updates {
        let Some(game) = games.iter().find(|game| &game.id == depot_game_id) else {
            continue;
        };
        let library_game = sqlx::query_scalar!(
            "SELECT game_id FROM game_sources WHERE store = ? AND external_id = ?",
            store,
            depot_game_id
        )
        .fetch_optional(&state.pool)
        .await;
        let game_id = match library_game {
            Ok(Some(game_id)) => game_id,
            Ok(None) => continue,
            Err(error) => {
                tracing::warn!(%error, "could not find the updated game");
                continue;
            }
        };
        let body = crate::notifications::NotificationBody::UpdateAvailable {
            game_id,
            title: game.title.clone(),
            to_version: game.version.clone(),
        };
        if let Err(error) =
            crate::notifications::add(&state.pool, &state.notifications, &profile_id, body).await
        {
            tracing::warn!(?error, "could not record an update notification");
        }
    }
}

/// Queues a new build of an installed game as a background download. A
/// failure is logged: the game page still offers **Update**.
async fn predownload(state: &AppState, depot_game_id: &str) {
    let store = Store::Depot.id();
    let installed = sqlx::query_scalar!(
        r#"SELECT install_path AS "install_path!" FROM game_sources
           WHERE store = ? AND external_id = ? AND is_installed = 1 AND install_path IS NOT NULL"#,
        store,
        depot_game_id
    )
    .fetch_optional(&state.pool)
    .await;
    let installed = match installed {
        Ok(Some(path)) => std::path::PathBuf::from(path),
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "could not look up an installed game to update");
            return;
        }
    };
    if let Err(error) =
        crate::downloads::enqueue_update(state, depot_game_id, installed, true).await
    {
        tracing::warn!(?error, "could not queue an update");
    }
}

/// Drops Depot games that are not installed and no longer offered.
async fn remove_remote_games(pool: &SqlitePool, keep: &[String]) -> CommandResult<()> {
    let store = Store::Depot.id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", game_id, external_id FROM game_sources WHERE store = ? AND is_installed = 0"#,
        store
    )
    .fetch_all(pool)
    .await?;
    for row in rows
        .into_iter()
        .filter(|row| !keep.contains(&row.external_id))
    {
        crate::library::remove_source(pool, row.id, &row.game_id).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_depot_errors() {
        let body = |code| {
            Some(ApiErrorBody {
                code,
                message: "message".to_owned(),
            })
        };
        let status = reqwest::StatusCode::UNAUTHORIZED;
        assert_eq!(
            depot_error(status, body(ApiErrorCode::Unauthorized)).code,
            ErrorCode::DepotKeyRefused
        );
        assert_eq!(
            depot_error(status, body(ApiErrorCode::RateLimited)).code,
            ErrorCode::DepotRefused
        );
        assert_eq!(depot_error(status, None).code, ErrorCode::Network);
    }
}
