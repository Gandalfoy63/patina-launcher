//! ProtonDB compatibility ratings for Steam games on Linux, cached for a day.

use serde::Deserialize;
use sqlx::SqlitePool;

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::model::ProtonDbSummary;

const SUMMARY_URL: &str = "https://www.protondb.com/api/v1/reports/summaries";
const CACHE_SECONDS: i64 = 24 * 60 * 60;
/// Cached marker for "ProtonDB has no reports", so a 404 is not refetched.
const NO_REPORTS: &str = "null";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    tier: String,
    confidence: Option<String>,
    total: Option<i32>,
}

pub async fn summary(
    pool: &SqlitePool,
    http: &reqwest::Client,
    steam_app_id: u32,
) -> CommandResult<Option<ProtonDbSummary>> {
    let url = format!("{SUMMARY_URL}/{steam_app_id}.json");
    let oldest_fresh = now_seconds() - CACHE_SECONDS;
    let cached = sqlx::query_scalar!(
        "SELECT body FROM http_cache WHERE url = ? AND fetched_at > ?",
        url,
        oldest_fresh
    )
    .fetch_optional(pool)
    .await?;

    let body = match cached {
        Some(body) => body,
        None => {
            let body = crate::http::get_text(http, &url)
                .await?
                .unwrap_or_else(|| NO_REPORTS.to_owned());
            let now = now_seconds();
            sqlx::query!(
                "INSERT INTO http_cache (url, body, fetched_at) VALUES (?, ?, ?)
                 ON CONFLICT (url) DO UPDATE SET body = excluded.body, fetched_at = excluded.fetched_at",
                url,
                body,
                now
            )
            .execute(pool)
            .await?;
            body
        }
    };
    Ok(parse(&body))
}

fn parse(body: &str) -> Option<ProtonDbSummary> {
    let summary: Summary = serde_json::from_str(body).ok()?;
    Some(ProtonDbSummary {
        tier: summary.tier,
        confidence: summary.confidence,
        total_reports: summary.total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_summary_and_ignores_extra_fields() {
        let summary = parse(r#"{"bestReportedTier":"platinum","confidence":"strong","score":0.9,"tier":"gold","total":321,"trendingTier":"gold"}"#)
            .expect("summary");
        assert_eq!(summary.tier, "gold");
        assert_eq!(summary.total_reports, Some(321));
    }

    #[test]
    fn no_reports_is_none() {
        assert!(parse(NO_REPORTS).is_none());
    }
}
