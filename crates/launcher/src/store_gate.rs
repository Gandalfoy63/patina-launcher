//! Steam's store answers about 200 calls every five minutes and then
//! refuses. Everything that asks it passes here, so what the person is
//! looking at goes before what the background reads ahead.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::{CommandError, CommandResult, ErrorCode};

/// How many calls fit in a span of time. Both numbers stay below Steam's own
/// limit, as other programs on this network count too.
struct Limits {
    window: Duration,
    calls: usize,
    /// Scrolling leaves the rest to what is typed or opened.
    reader_calls: usize,
    /// The background leaves the rest to the person.
    background_calls: usize,
}

/// Every page of the store together.
const STORE_LIMITS: Limits = Limits {
    window: Duration::from_secs(5 * 60),
    calls: 180,
    reader_calls: 180,
    background_calls: 100,
};
/// The search page has a limit of its own: measured on 2026-12-23, it refuses
/// the 31st call within a minute and answers again a minute later, while the
/// rest of the store goes on answering.
const SEARCH_LIMITS: Limits = Limits {
    window: Duration::from_secs(60),
    calls: 26,
    reader_calls: 20,
    background_calls: 10,
};
/// Steam's query and item services, on another host. Their limit is not
/// known; this only keeps a mistake here from asking without end.
const SERVICE_LIMITS: Limits = Limits {
    window: Duration::from_secs(5 * 60),
    calls: 600,
    reader_calls: 600,
    background_calls: 400,
};
/// The background stays silent this long after a call for the person.
const QUIET_AFTER_PERSON: Duration = Duration::from_secs(3);
/// Nobody waits longer than this for a page; an error says more.
const LONGEST_WAIT: Duration = Duration::from_secs(8);
const FIRST_PAUSE: Duration = Duration::from_secs(60);
const LONGEST_PAUSE: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    /// Someone waits for the answer.
    Person,
    /// Someone goes on down a list. They wait too, but one who scrolls must
    /// not use up the calls that the search field needs.
    Reader,
    Background,
}

#[derive(Default)]
struct Calls {
    made: VecDeque<Instant>,
    last_for_person: Option<Instant>,
    refused_until: Option<Instant>,
    refusals: u32,
}

pub struct StoreGate {
    limits: Limits,
    calls: Mutex<Calls>,
}

impl StoreGate {
    pub fn for_store() -> Self {
        Self {
            limits: STORE_LIMITS,
            calls: Mutex::default(),
        }
    }

    pub fn for_search_page() -> Self {
        Self {
            limits: SEARCH_LIMITS,
            calls: Mutex::default(),
        }
    }

    pub fn for_services() -> Self {
        Self {
            limits: SERVICE_LIMITS,
            calls: Mutex::default(),
        }
    }

    /// Waits for a turn. A person is told when that would take too long.
    pub async fn enter(&self, asker: Asker) -> CommandResult<()> {
        let since = Instant::now();
        loop {
            let Err(wait) = self.try_enter(asker, Instant::now()) else {
                return Ok(());
            };
            if asker != Asker::Background && since.elapsed() + wait > LONGEST_WAIT {
                return Err(CommandError::new(
                    ErrorCode::Network,
                    "the store asked to slow down",
                ));
            }
            tokio::time::sleep(wait).await;
        }
    }

    /// Takes a turn, or says how long to wait before asking again.
    fn try_enter(&self, asker: Asker, now: Instant) -> Result<(), Duration> {
        let mut calls = self
            .calls
            .lock()
            .expect("store gate lock is never poisoned");
        while calls
            .made
            .front()
            .is_some_and(|made| now.duration_since(*made) >= self.limits.window)
        {
            calls.made.pop_front();
        }
        if let Some(until) = calls.refused_until.filter(|until| *until > now) {
            return Err(until - now);
        }
        let limit = match asker {
            Asker::Person => self.limits.calls,
            Asker::Reader => self.limits.reader_calls,
            Asker::Background => self.limits.background_calls,
        };
        if calls.made.len() >= limit {
            // Room comes back once enough of the oldest calls leave the window.
            let leaves = calls.made[calls.made.len() - limit];
            return Err(self
                .limits
                .window
                .saturating_sub(now.duration_since(leaves)));
        }
        if asker == Asker::Background
            && let Some(last) = calls.last_for_person
            && now.duration_since(last) < QUIET_AFTER_PERSON
        {
            return Err(QUIET_AFTER_PERSON - now.duration_since(last));
        }
        calls.made.push_back(now);
        if asker != Asker::Background {
            calls.last_for_person = Some(now);
        }
        Ok(())
    }

    /// Notes the store's answer: after "too many requests" nobody asks for a
    /// minute, then longer each time it says so again.
    pub fn note<T>(&self, answer: &patina_metadata::Result<T>) {
        let mut calls = self
            .calls
            .lock()
            .expect("store gate lock is never poisoned");
        match answer {
            Ok(_) => calls.refusals = 0,
            Err(patina_metadata::MetadataError::RateLimited) => {
                let pause = FIRST_PAUSE * 2u32.saturating_pow(calls.refusals.min(4));
                calls.refusals += 1;
                calls.refused_until = Some(Instant::now() + pause.min(LONGEST_PAUSE));
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_leaves_room_for_the_person() {
        let gate = StoreGate::for_store();
        let start = Instant::now();
        for _ in 0..STORE_LIMITS.background_calls {
            assert!(gate.try_enter(Asker::Background, start).is_ok());
        }
        assert_eq!(
            gate.try_enter(Asker::Background, start),
            Err(STORE_LIMITS.window)
        );
        for _ in STORE_LIMITS.background_calls..STORE_LIMITS.calls {
            assert!(gate.try_enter(Asker::Person, start).is_ok());
        }
        assert!(gate.try_enter(Asker::Person, start).is_err());
        let later = start + STORE_LIMITS.window;
        assert!(gate.try_enter(Asker::Person, later).is_ok());
        assert!(
            gate.try_enter(Asker::Background, later).is_err(),
            "the person just asked"
        );
        assert!(
            gate.try_enter(Asker::Background, later + QUIET_AFTER_PERSON)
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_refusal_stops_every_call_for_a_while() {
        let gate = StoreGate::for_store();
        gate.note::<()>(&Err(patina_metadata::MetadataError::RateLimited));
        let error = gate.enter(Asker::Person).await.expect_err("refused");
        assert_eq!(error.code, ErrorCode::Network);
        let wait = gate
            .try_enter(Asker::Background, Instant::now())
            .expect_err("refused");
        assert!(wait <= FIRST_PAUSE);
        gate.note::<()>(&Err(patina_metadata::MetadataError::RateLimited));
        let longer = gate
            .try_enter(Asker::Person, Instant::now())
            .expect_err("still refused");
        assert!(longer > FIRST_PAUSE);
    }

    #[test]
    fn the_search_page_never_gets_thirty_calls_a_minute() {
        let gate = StoreGate::for_search_page();
        let start = Instant::now();
        let made = (0..100)
            .filter(|_| gate.try_enter(Asker::Person, start).is_ok())
            .count();
        assert!(made < 30);
        let later = start + Duration::from_secs(60);
        assert!(gate.try_enter(Asker::Person, later).is_ok());
    }

    #[test]
    fn scrolling_leaves_calls_for_the_search_field() {
        let gate = StoreGate::for_search_page();
        let start = Instant::now();
        let count = |asker| {
            (0..100)
                .filter(|_| gate.try_enter(asker, start).is_ok())
                .count()
        };
        assert_eq!(count(Asker::Reader), SEARCH_LIMITS.reader_calls);
        assert!(count(Asker::Person) >= 5);
    }
}
