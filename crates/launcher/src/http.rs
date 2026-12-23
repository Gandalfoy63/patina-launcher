//! Small HTTP helpers with size limits. Every request uses the shared client,
//! which has connect and total timeouts.

use std::path::Path;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;

use crate::error::{CommandError, CommandResult, ErrorCode};

/// A fast connection brings thousands of chunks a second; a progress bar
/// needs a few steps. The bar's own transition smooths them.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// Downloads `url` to `destination` through a temporary file, so a failed
/// download never leaves a half-written file in place. Returns `false` on a
/// 404, which callers treat as "this file does not exist".
pub async fn download_to(
    http: &reqwest::Client,
    url: &str,
    destination: &Path,
    max_bytes: u64,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> CommandResult<bool> {
    let response = http.get(url).send().await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(false);
    }
    let response = response.error_for_status()?;
    let total = response.content_length();
    if total.is_some_and(|total| total > max_bytes) {
        return Err(CommandError::new(
            ErrorCode::Network,
            "download larger than allowed",
        ));
    }

    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let partial = destination.with_extension("partial");
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut received: u64 = 0;
    let mut reported_at = Instant::now();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(error) => {
                drop(file);
                let _ = tokio::fs::remove_file(&partial).await;
                return Err(error.into());
            }
        };
        received += chunk.len() as u64;
        if received > max_bytes {
            drop(file);
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(CommandError::new(
                ErrorCode::Network,
                "download larger than allowed",
            ));
        }
        file.write_all(&chunk).await?;
        if reported_at.elapsed() >= PROGRESS_INTERVAL {
            reported_at = Instant::now();
            on_progress(received, total);
        }
    }
    on_progress(received, total);
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&partial, destination).await?;
    Ok(true)
}

pub async fn get_text(http: &reqwest::Client, url: &str) -> CommandResult<Option<String>> {
    let response = http.get(url).send().await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    Ok(Some(response.error_for_status()?.text().await?))
}
