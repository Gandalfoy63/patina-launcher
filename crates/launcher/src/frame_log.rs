//! Reads a MangoHud frame log and sums a session up: average and 1 % low
//! frame rate, stutters, the hottest the CPU and GPU got, and the frame rate
//! over time for the chart. MangoHud writes CSV: a few lines of system
//! details, then a header with `fps` and `frametime` among its columns, then
//! one line per frame (`log_interval=0`).

use std::io::BufRead;

/// Fewer frames, or a shorter run, say nothing about how a game runs.
pub const MIN_FRAMES: usize = 300;
pub const MIN_SECONDS: f64 = 60.0;
/// Points in the chart of a session.
pub const TIMELINE_POINTS: usize = 60;
/// A frame is a stutter when it takes this many times the session's median
/// frame and at least `STUTTER_MIN_MS`, so a steady 30 FPS game has none.
const STUTTER_FACTOR: f32 = 2.0;
const STUTTER_MIN_MS: f32 = 25.0;
/// Longer frames are a pause (a menu, a loading screen, the window hidden),
/// not a frame of play.
const MAX_FRAME_MS: f32 = 1000.0;
const LOW_PERCENTILE: f64 = 0.99;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct FrameLog {
    /// Frame times in milliseconds.
    pub frame_times: Vec<f32>,
    pub max_cpu_temp: Option<f32>,
    pub max_gpu_temp: Option<f32>,
    pub max_ram_gb: Option<f32>,
    pub cpu_name: Option<String>,
    pub gpu_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub frame_count: usize,
    pub seconds: f64,
    pub average_fps: f32,
    pub low_fps: f32,
    pub stutter_count: u32,
    pub timeline: Vec<f32>,
}

struct Columns {
    frame_time: usize,
    cpu_temp: Option<usize>,
    gpu_temp: Option<usize>,
    ram: Option<usize>,
}

fn max_of(current: Option<f32>, value: Option<f32>) -> Option<f32> {
    match (current, value) {
        (Some(current), Some(value)) => Some(current.max(value)),
        (None, value) => value,
        (current, None) => current,
    }
}

/// A reading above zero; MangoHud writes 0 for what it cannot read.
fn reading(fields: &[&str], index: Option<usize>) -> Option<f32> {
    let value: f32 = fields.get(index?)?.trim().parse().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

/// Reads a log line by line. Unreadable lines are skipped.
pub fn read(reader: impl BufRead) -> std::io::Result<FrameLog> {
    let mut log = FrameLog::default();
    let mut columns: Option<Columns> = None;
    let mut system_header: Option<Vec<String>> = None;
    for line in reader.lines() {
        let line = line?;
        let fields: Vec<&str> = line.split(',').collect();
        let Some(columns) = &columns else {
            let names: Vec<String> = fields
                .iter()
                .map(|field| field.trim().to_ascii_lowercase())
                .collect();
            let find = |name: &str| names.iter().position(|field| field == name);
            if let (Some(_), Some(frame_time)) = (find("fps"), find("frametime")) {
                columns = Some(Columns {
                    frame_time,
                    cpu_temp: find("cpu_temp"),
                    gpu_temp: find("gpu_temp"),
                    ram: find("ram_used"),
                });
            } else if find("cpu").is_some() && find("gpu").is_some() {
                system_header = Some(names);
            } else if let Some(header) = system_header.take() {
                let value = |name: &str| {
                    let index = header.iter().position(|field| field == name)?;
                    let text = fields.get(index)?.trim();
                    (!text.is_empty()).then(|| text.to_owned())
                };
                log.cpu_name = value("cpu");
                log.gpu_name = value("gpu");
            }
            continue;
        };
        let Some(frame_time) = reading(&fields, Some(columns.frame_time)) else {
            continue;
        };
        if frame_time > MAX_FRAME_MS {
            continue;
        }
        log.frame_times.push(frame_time);
        log.max_cpu_temp = max_of(log.max_cpu_temp, reading(&fields, columns.cpu_temp));
        log.max_gpu_temp = max_of(log.max_gpu_temp, reading(&fields, columns.gpu_temp));
        log.max_ram_gb = max_of(log.max_ram_gb, reading(&fields, columns.ram));
    }
    Ok(log)
}

fn fps_of(milliseconds: f64, frames: usize) -> f32 {
    (frames as f64 * 1000.0 / milliseconds) as f32
}

/// The session in numbers, or `None` when it is too short to tell.
pub fn summarize(frame_times: &[f32]) -> Option<Summary> {
    let total_ms: f64 = frame_times.iter().map(|&time| f64::from(time)).sum();
    if frame_times.len() < MIN_FRAMES || total_ms < MIN_SECONDS * 1000.0 {
        return None;
    }
    let mut sorted = frame_times.to_vec();
    sorted.sort_by(f32::total_cmp);
    let median = sorted[sorted.len() / 2];
    let low_index = ((sorted.len() as f64 * LOW_PERCENTILE).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    let stutter_threshold = (median * STUTTER_FACTOR).max(STUTTER_MIN_MS);
    let stutter_count = frame_times
        .iter()
        .filter(|&&time| time > stutter_threshold)
        .count();

    let slice_ms = total_ms / TIMELINE_POINTS as f64;
    let mut timeline = Vec::with_capacity(TIMELINE_POINTS);
    let (mut slice_time, mut slice_frames) = (0.0_f64, 0_usize);
    for &time in frame_times {
        slice_time += f64::from(time);
        slice_frames += 1;
        if slice_time >= slice_ms && timeline.len() < TIMELINE_POINTS - 1 {
            timeline.push(fps_of(slice_time, slice_frames));
            (slice_time, slice_frames) = (0.0, 0);
        }
    }
    if slice_frames > 0 {
        timeline.push(fps_of(slice_time, slice_frames));
    }

    Some(Summary {
        frame_count: frame_times.len(),
        seconds: total_ms / 1000.0,
        average_fps: fps_of(total_ms, frame_times.len()),
        low_fps: 1000.0 / sorted[low_index],
        stutter_count: u32::try_from(stutter_count).unwrap_or(u32::MAX),
        timeline,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "os,cpu,gpu,ram,kernel,driver,cpuscheduler
Arch Linux,AMD Ryzen 7 5800X,AMD Radeon RX 6800,32 GB,7.3.8,Mesa 26.1,performance
--------------------FRAME METRICS--------------------
fps,frametime,cpu_load,cpu_power,gpu_load,cpu_temp,gpu_temp,gpu_core_clock,gpu_mem_clock,gpu_vram_used,gpu_power,ram_used,swap_used,process_rss,elapsed
";

    fn log_with(frames: &[(f32, f32)]) -> String {
        let mut text = LOG.to_owned();
        for (index, (time, temp)) in frames.iter().enumerate() {
            text.push_str(&format!(
                "{:.1},{time},20,30,90,{temp},70,2000,1000,4.1,150,9.5,0,2.2,{}\n",
                1000.0 / time,
                index
            ));
        }
        text
    }

    #[test]
    fn reads_the_frames_and_the_system_details() {
        let text = log_with(&[(16.7, 60.0), (16.6, 64.0), (5000.0, 99.0)]) + "garbage\n";
        let log = read(text.as_bytes()).unwrap();
        assert_eq!(log.frame_times, [16.7, 16.6], "a pause is no frame");
        assert_eq!(log.max_cpu_temp, Some(64.0));
        assert_eq!(log.max_gpu_temp, Some(70.0));
        assert_eq!(log.max_ram_gb, Some(9.5));
        assert_eq!(log.cpu_name.as_deref(), Some("AMD Ryzen 7 5800X"));
        assert_eq!(log.gpu_name.as_deref(), Some("AMD Radeon RX 6800"));
    }

    #[test]
    fn sums_a_session_up() {
        // A minute and a half at 60 FPS with ten 100 ms hitches.
        let mut frames = vec![1000.0 / 60.0; 5400];
        for index in 0..10 {
            frames[index * 500 + 7] = 100.0;
        }
        let summary = summarize(&frames).unwrap();
        assert_eq!(summary.frame_count, 5400);
        assert_eq!(summary.stutter_count, 10);
        assert!(
            (summary.average_fps - 59.45).abs() < 0.1,
            "{}",
            summary.average_fps
        );
        assert!(
            (summary.low_fps - 60.0).abs() < 0.1,
            "under 1 % of frames hitch"
        );
        assert_eq!(summary.timeline.len(), TIMELINE_POINTS);
        assert!(
            summary
                .timeline
                .iter()
                .all(|&fps| fps > 45.0 && fps <= 61.0)
        );

        let mut slow = vec![1000.0 / 30.0; 3000];
        for frame in slow.iter_mut().take(60) {
            *frame = 50.0;
        }
        let summary = summarize(&slow).unwrap();
        assert_eq!(summary.stutter_count, 0, "50 ms is not twice a 33 ms frame");
        assert!((summary.low_fps - 20.0).abs() < 0.1);
    }

    #[test]
    fn short_sessions_have_no_summary() {
        assert!(summarize(&[16.6; 200]).is_none());
        assert!(summarize(&[5.0; 1000]).is_none(), "five seconds");
    }
}
