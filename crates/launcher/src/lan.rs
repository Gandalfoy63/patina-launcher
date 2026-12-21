//! Finds a linked Depot again on the local network when its address changed.
//!
//! Only Depots in LAN mode announce themselves, with their certificate
//! fingerprint. A launcher looks for the fingerprint it pinned, so another
//! machine cannot pose as its Depot: the pinned TLS check still applies to the
//! new address.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use patina_core::api::{DEPOT_MDNS_FINGERPRINT_KEY, DEPOT_MDNS_SERVICE};

/// How long to listen for announcements.
const BROWSE_TIME: Duration = Duration::from_secs(3);

/// The base URL for an announced address.
pub fn depot_url(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(ip) => format!("https://{ip}:{port}"),
        IpAddr::V6(ip) => format!("https://[{ip}]:{port}"),
    }
}

/// Prefers IPv4, then a global IPv6 address: link-local IPv6 needs a scope
/// id that URLs cannot carry.
fn best_address(addresses: impl IntoIterator<Item = IpAddr>) -> Option<IpAddr> {
    let mut addresses: Vec<IpAddr> = addresses
        .into_iter()
        .filter(|ip| match ip {
            IpAddr::V4(_) => true,
            IpAddr::V6(ip) => !ip.is_unicast_link_local(),
        })
        .collect();
    addresses.sort_by_key(|ip| (ip.is_ipv6(), *ip));
    addresses.into_iter().next()
}

/// Blocking: listens for up to three seconds for the Depot with this
/// certificate fingerprint and returns its URL.
pub fn find_depot(fingerprint: &str) -> Option<String> {
    let daemon = ServiceDaemon::new()
        .map_err(|error| tracing::warn!(%error, "could not start mDNS discovery"))
        .ok()?;
    let found = browse(&daemon, fingerprint);
    if let Err(error) = daemon.shutdown() {
        tracing::warn!(%error, "could not stop mDNS discovery");
    }
    found
}

fn browse(daemon: &ServiceDaemon, fingerprint: &str) -> Option<String> {
    let events = daemon
        .browse(DEPOT_MDNS_SERVICE)
        .map_err(|error| tracing::warn!(%error, "could not browse for Depots"))
        .ok()?;
    let deadline = Instant::now() + BROWSE_TIME;
    loop {
        let remaining = deadline.checked_duration_since(Instant::now())?;
        let event = events.recv_timeout(remaining).ok()?;
        let ServiceEvent::ServiceResolved(service) = event else {
            continue;
        };
        let announced = service.get_property_val_str(DEPOT_MDNS_FINGERPRINT_KEY);
        if !announced.is_some_and(|announced| announced.eq_ignore_ascii_case(fingerprint)) {
            continue;
        }
        let addresses = service
            .get_addresses()
            .iter()
            .map(|address| address.to_ip_addr());
        if let Some(ip) = best_address(addresses) {
            return Some(depot_url(ip, service.get_port()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls_for_both_address_families() {
        assert_eq!(
            depot_url("192.168.1.20".parse().unwrap(), 8787),
            "https://192.168.1.20:8787"
        );
        assert_eq!(
            depot_url("2001:db8::1".parse().unwrap(), 8787),
            "https://[2001:db8::1]:8787"
        );
    }

    #[test]
    fn prefers_ipv4_and_skips_link_local_ipv6() {
        let addresses: Vec<IpAddr> = ["fe80::1", "2001:db8::1", "192.168.1.20"]
            .iter()
            .map(|text| text.parse().unwrap())
            .collect();
        assert_eq!(
            best_address(addresses),
            Some("192.168.1.20".parse().unwrap())
        );
        let only_link_local: Vec<IpAddr> = vec!["fe80::1".parse().unwrap()];
        assert_eq!(best_address(only_link_local), None);
    }

    /// Sends real mDNS packets on the local network, so it only runs on
    /// request: `cargo test -p patina-launcher lan -- --ignored`.
    #[test]
    #[ignore = "uses the local network"]
    fn finds_an_announced_depot_by_fingerprint() {
        use std::collections::HashMap;

        const PORT: u16 = 18_790;
        let fingerprint = "00".repeat(32);
        let daemon = ServiceDaemon::new().unwrap();
        let info = mdns_sd::ServiceInfo::new(
            DEPOT_MDNS_SERVICE,
            "Patina test depot",
            "patina-depot-test.local.",
            (),
            PORT,
            HashMap::from([(DEPOT_MDNS_FINGERPRINT_KEY.to_owned(), fingerprint.clone())]),
        )
        .unwrap()
        .enable_addr_auto();
        daemon.register(info).unwrap();

        let found = find_depot(&fingerprint).expect("the announced Depot is found");
        assert!(found.starts_with("https://") && found.ends_with(&format!(":{PORT}")));
        assert_eq!(
            find_depot(&"11".repeat(32)),
            None,
            "another fingerprint is not a match"
        );
        daemon.shutdown().unwrap();
    }
}
