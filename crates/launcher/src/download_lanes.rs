//! How many files a download fetches at once, and which. A small file is
//! mostly waiting for the answer, so many run together; a large one fills the
//! connection by itself, so only a few do. The number follows the measured
//! speed: nothing to set.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// From this size on, a file is limited by the connection, not by requests.
const LARGE_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MIN_LANES: usize = 3;
const START_LANES: usize = 8;
const MAX_LANES: usize = 32;
/// Large files at once: one in this many lanes, and at least two.
const LANES_PER_LARGE_FILE: usize = 4;
const MIN_LARGE_FILES: usize = 2;
/// How often the speed is compared.
pub const ADJUST_INTERVAL: Duration = Duration::from_secs(2);
/// What asking for a file counts as beside its bytes, so a run of tiny files
/// does not look like a slow connection.
const REQUEST_WORK_BYTES: u64 = 256 * 1024;
/// Smaller changes of speed than this are chance.
const NOTICEABLE: f64 = 0.08;

/// The number of files fetched at once. It climbs while more files make the
/// download faster and steps back once they do not, over and over, so it
/// follows a connection or a Depot whose speed changes.
#[derive(Debug)]
pub struct Lanes {
    count: usize,
    is_growing: bool,
    last_rate: Option<f64>,
}

impl Default for Lanes {
    fn default() -> Self {
        Self {
            count: START_LANES,
            is_growing: true,
            last_rate: None,
        }
    }
}

impl Lanes {
    pub fn count(&self) -> usize {
        self.count
    }

    fn large_files(&self) -> usize {
        (self.count / LANES_PER_LARGE_FILE).max(MIN_LARGE_FILES)
    }

    /// Compares what was done since the last time, with every lane in use.
    pub fn adjust(&mut self, bytes: u64, files: u64, elapsed: Duration) {
        let work = bytes.saturating_add(files.saturating_mul(REQUEST_WORK_BYTES));
        // The precision lost here is far below what counts as a change.
        #[allow(clippy::cast_precision_loss)]
        let rate = work as f64 / elapsed.as_secs_f64().max(0.001);
        if let Some(last) = self.last_rate {
            let is_faster = rate > last * (1.0 + NOTICEABLE);
            let is_slower = rate < last * (1.0 - NOTICEABLE);
            // As fast with more files at once: they only load the Depot.
            if is_slower || (self.is_growing && !is_faster) {
                self.is_growing = !self.is_growing;
            }
        }
        self.last_rate = Some(rate);
        self.count = if self.is_growing {
            (self.count + (self.count / 2).max(1)).min(MAX_LANES)
        } else {
            (self.count - (self.count / 4).max(1)).max(MIN_LANES)
        };
    }

    /// The last files leave lanes empty: their speed says nothing.
    pub fn forget_speed(&mut self) {
        self.last_rate = None;
    }
}

/// A file to start: its place in the game's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Next {
    pub index: usize,
    pub is_large: bool,
}

/// The files left to fetch, large ones apart: they run beside the small ones
/// from the start, so the connection is busy while small ones wait.
#[derive(Debug)]
pub struct FileQueue {
    large: VecDeque<usize>,
    small: VecDeque<usize>,
    running_large: usize,
    running_small: usize,
}

impl FileQueue {
    pub fn new(sizes: impl Iterator<Item = u64>) -> Self {
        let (mut large, mut small) = (VecDeque::new(), VecDeque::new());
        for (index, size) in sizes.enumerate() {
            if size >= LARGE_FILE_BYTES {
                large.push_back(index);
            } else {
                small.push_back(index);
            }
        }
        Self {
            large,
            small,
            running_large: 0,
            running_small: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.large.is_empty() && self.small.is_empty()
    }

    pub fn running(&self) -> usize {
        self.running_large + self.running_small
    }

    /// The next file, when a lane is free for it.
    pub fn start(&mut self, lanes: &Lanes) -> Option<Next> {
        if self.running() >= lanes.count() {
            return None;
        }
        if self.running_large < lanes.large_files()
            && let Some(index) = self.large.pop_front()
        {
            self.running_large += 1;
            return Some(Next {
                index,
                is_large: true,
            });
        }
        let index = self.small.pop_front()?;
        self.running_small += 1;
        Some(Next {
            index,
            is_large: false,
        })
    }

    pub fn finish(&mut self, next: Next) {
        if next.is_large {
            self.running_large -= 1;
        } else {
            self.running_small -= 1;
        }
    }
}

const PACE_WINDOW: Duration = Duration::from_secs(60);
/// The widest gap between requests: a limit met early says little about its size.
const MAX_GAP: Duration = Duration::from_millis(200);

/// Shared by the lanes. Requests go out at once until the Depot, or a proxy in
/// front of it, asks to slow down. Then all wait as asked and go on a little
/// slower than what was refused, instead of running into the limit again.
#[derive(Debug, Default)]
pub struct RequestPace(Mutex<Pace>);

#[derive(Debug, Default)]
struct Pace {
    sent: VecDeque<Instant>,
    gap: Duration,
    next: Option<Instant>,
    held_until: Option<Instant>,
    eased_at: Option<Instant>,
}

impl RequestPace {
    /// Takes a turn: how long to wait before sending.
    pub fn turn(&self, now: Instant) -> Duration {
        let mut pace = self.0.lock().expect("pace lock is never poisoned");
        while pace
            .sent
            .front()
            .is_some_and(|sent| now.saturating_duration_since(*sent) >= PACE_WINDOW)
        {
            pace.sent.pop_front();
        }
        // No refusal for a while: try a little faster.
        if pace
            .eased_at
            .is_some_and(|eased| now.saturating_duration_since(eased) >= PACE_WINDOW)
        {
            pace.gap = pace.gap * 4 / 5;
            pace.eased_at = Some(now);
        }
        let at = pace.next.map_or(now, |next| next.max(now));
        pace.next = Some(at + pace.gap);
        pace.sent.push_back(at);
        at.saturating_duration_since(now)
    }

    /// The request was refused, to be sent again after `wait`.
    pub fn refused(&self, now: Instant, wait: Duration) {
        let mut pace = self.0.lock().expect("pace lock is never poisoned");
        // The other lanes hear the same refusal: it counts once.
        if pace.held_until.is_some_and(|until| now < until) {
            return;
        }
        let sent = u32::try_from(pace.sent.len()).unwrap_or(u32::MAX).max(1);
        // Nine tenths of what was sent in the last minute.
        pace.gap = (PACE_WINDOW * 10 / 9 / sent).min(MAX_GAP);
        let until = now + wait;
        pace.held_until = Some(until);
        pace.next = Some(until);
        pace.eased_at = Some(until);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    /// Runs the controller against a server that is `per_lane` fast for each
    /// file at once up to `knee` of them, and returns the counts it settled on.
    fn settle(knee: usize, bytes_per_lane: u64, files_per_lane: u64) -> Vec<usize> {
        let mut lanes = Lanes::default();
        let mut counts = Vec::new();
        for round in 0..60 {
            let useful = lanes.count().min(knee) as u64;
            // A little noise, always the same.
            let noise = 98 + (round * 7) % 5;
            lanes.adjust(
                useful * bytes_per_lane * noise / 100,
                useful * files_per_lane,
                ADJUST_INTERVAL,
            );
            counts.push(lanes.count());
        }
        counts.split_off(20)
    }

    #[test]
    fn many_small_files_use_many_lanes() {
        // Each answer takes long, whatever runs beside it.
        let counts = settle(usize::MAX, 200_000, 10);
        assert!(counts.iter().all(|count| *count >= 18), "{counts:?}");
    }

    #[test]
    fn a_full_connection_uses_few_lanes() {
        let counts = settle(3, 20 * MIB, 0);
        assert!(counts.iter().all(|count| *count <= 6), "{counts:?}");
    }

    #[test]
    fn stays_near_the_point_where_more_stops_helping() {
        let counts = settle(12, MIB, 10);
        let average = counts.iter().sum::<usize>() / counts.len();
        assert!((9..=18).contains(&average), "{counts:?}");
        assert!(
            counts
                .iter()
                .all(|count| (MIN_LANES..=MAX_LANES).contains(count))
        );
    }

    #[test]
    fn large_files_run_beside_small_ones() {
        let sizes = [10, 200 * MIB, 20, 300 * MIB, 30, 400 * MIB, 40];
        let mut queue = FileQueue::new(sizes.into_iter());
        let lanes = Lanes::default();
        let started: Vec<Next> = std::iter::from_fn(|| queue.start(&lanes)).collect();
        let indexes: Vec<usize> = started.iter().map(|next| next.index).collect();
        assert_eq!(indexes, [1, 3, 0, 2, 4, 6], "two large ones at once");
        assert!(!queue.is_empty());
        queue.finish(started[2]);
        assert_eq!(
            queue.start(&lanes),
            None,
            "a small file frees no large lane"
        );
        queue.finish(started[0]);
        assert_eq!(queue.start(&lanes).map(|next| next.index), Some(5));
        assert!(queue.is_empty());
        assert_eq!(queue.running(), 5);
    }

    #[test]
    fn never_starts_more_than_the_lanes() {
        let mut queue = FileQueue::new(std::iter::repeat_n(1, 100));
        let lanes = Lanes::default();
        assert_eq!(
            std::iter::from_fn(|| queue.start(&lanes)).count(),
            START_LANES
        );
    }

    #[test]
    fn requests_slow_down_only_when_asked() {
        let pace = RequestPace::default();
        let start = Instant::now();
        for _ in 0..1200 {
            assert_eq!(pace.turn(start), Duration::ZERO);
        }
        let wait = Duration::from_secs(30);
        pace.refused(start, wait);
        // Heard by a second lane a moment later: nothing changes.
        pace.refused(start + Duration::from_millis(5), wait * 2);
        assert_eq!(pace.turn(start), wait);
        let gap = pace.turn(start) - wait;
        let per_minute = PACE_WINDOW.as_secs_f64() / gap.as_secs_f64();
        assert!((1070.0..1090.0).contains(&per_minute), "{per_minute}");
    }

    #[test]
    fn a_limit_met_at_once_does_not_stall_the_download() {
        let pace = RequestPace::default();
        let start = Instant::now();
        pace.turn(start);
        pace.refused(start, Duration::from_secs(1));
        let first = pace.turn(start);
        assert_eq!(pace.turn(start) - first, MAX_GAP);
        // And it eases when nothing is refused any more.
        let later = start + Duration::from_secs(90);
        let first = pace.turn(later);
        assert_eq!(pace.turn(later) - first, MAX_GAP * 4 / 5);
    }
}
