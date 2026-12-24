//! Limits wrong passwords where they come from, so guessing never locks out someone else.
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, StatusCode, request::Parts},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    convert::Infallible,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(15 * 60);
/// Wrong passwords for one account, from one address.
const PER_ACCOUNT: u32 = 5;
/// Wrong passwords for any account, from one address. Offices and mobile carriers share theirs.
const PER_ADDRESS: u32 = 30;

type Key = [u8; 32];

/// Attempts by key, with the end of their window. In memory: a restart only clears the counts.
#[derive(Clone, Default)]
pub struct Attempts(Arc<Mutex<HashMap<Key, (u32, Instant)>>>);

impl Attempts {
    /// Counts the attempt before the password is checked, so parallel guesses cannot pass
    /// the limit together. Refused attempts do not count.
    fn take(&self, address: IpAddr, account: &str, now: Instant) -> bool {
        let mut counts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        counts.retain(|_, (_, end)| *end > now);
        let keys = keys(address, account);
        if keys.iter().any(|(key, limit)| counts.get(key).is_some_and(|(count, _)| count >= limit)) {
            return false;
        }
        for (key, _) in keys {
            counts.entry(key).or_insert((0, now + WINDOW)).0 += 1;
        }
        true
    }

    /// The password was right: the account starts over and the address gets the attempt back.
    fn clear(&self, address: IpAddr, account: &str) {
        let [(account, _), (address, _)] = keys(address, account);
        let mut counts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        counts.remove(&account);
        if let Some((count, _)) = counts.get_mut(&address) {
            *count = count.saturating_sub(1);
        }
    }
}

fn keys(address: IpAddr, account: &str) -> [(Key, u32); 2] {
    let key = |text: String| Sha256::digest(text).into();
    // Without the visitor's address, the total would lock everyone behind the same proxy.
    let total = if internal(address) { u32::MAX } else { PER_ADDRESS };
    [(key(format!("{address} {account}")), PER_ACCOUNT), (key(address.to_string()), total)]
}

fn internal(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_loopback() || ip.is_unicast_link_local(),
    }
}

/// The proxy in front of the API appends the visitor's address to X-Forwarded-For. Only that
/// last value counts, and only when the connection itself comes from an internal network.
fn visitor_address(peer: Option<IpAddr>, headers: &HeaderMap) -> IpAddr {
    let peer = peer.unwrap_or(Ipv4Addr::LOCALHOST.into()).to_canonical();
    let list = headers.get_all("x-forwarded-for").iter().next_back().and_then(|value| value.to_str().ok());
    let last = list.and_then(|list| list.rsplit(',').next()?.trim().parse::<IpAddr>().ok());
    let address = last.filter(|_| internal(peer)).map_or(peer, |ip| ip.to_canonical());
    match address {
        // Whoever has one public IPv6 address has its whole /64.
        IpAddr::V6(ip) if !internal(address) => Ipv6Addr::from_bits(ip.to_bits() >> 64 << 64).into(),
        ip => ip,
    }
}

/// Who sent the request, for the password limits.
pub struct Visitor {
    attempts: Attempts,
    address: IpAddr,
}

impl Visitor {
    /// Call before checking any password. `account` includes the stored hash, so a new
    /// password starts a new count.
    pub fn attempt(&self, account: &str) -> Result<(), (StatusCode, &'static str)> {
        if self.attempts.take(self.address, account, Instant::now()) {
            return Ok(());
        }
        Err((
            StatusCode::TOO_MANY_REQUESTS,
            "Muitas tentativas. Aguarde 15 minutos e tente novamente.",
        ))
    }

    /// Call after the right password.
    pub fn succeed(&self, account: &str) {
        self.attempts.clear(self.address, account);
    }
}

impl<S: Sync> FromRequestParts<S> for Visitor {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|info| info.0.ip());
        Ok(Self {
            attempts: parts.extensions.get::<Attempts>().cloned().unwrap_or_default(),
            address: visitor_address(peer, &parts.headers),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn limits_by_account_and_by_address() {
        let (attempts, start) = (Attempts::default(), Instant::now());
        let (office, home, proxy) = (ip("203.0.113.7"), ip("198.51.100.4"), ip("10.0.1.5"));
        for _ in 0..PER_ACCOUNT {
            assert!(attempts.take(office, "ana", start));
        }
        assert!(!attempts.take(office, "ana", start));
        assert!(attempts.take(home, "ana", start));

        // Many accounts from one address have a limit of their own.
        for n in PER_ACCOUNT..PER_ADDRESS {
            assert!(attempts.take(office, &format!("login {n}"), start));
        }
        assert!(!attempts.take(office, "bia", start));
        assert!(attempts.take(home, "bia", start));
        // The right password gives back one attempt, not all of them.
        attempts.clear(office, "ana");
        assert!(attempts.take(office, "bia", start));
        assert!(!attempts.take(office, "bia", start));

        // Insisting does not postpone the end of the window, which also frees the memory.
        assert!(!attempts.take(office, "ana", start + WINDOW - Duration::from_secs(1)));
        assert!(attempts.take(office, "ana", start + WINDOW));
        assert_eq!(attempts.0.lock().unwrap().len(), 2);

        // A proxy that hides the visitor must not become a single limit for everyone.
        for n in 0..PER_ADDRESS * 2 {
            assert!(attempts.take(proxy, &format!("login {n}"), start));
        }
    }

    #[test]
    fn finds_the_visitor_address() {
        let find = |peer: &str, forwarded: &[&str]| {
            let mut headers = HeaderMap::new();
            for value in forwarded {
                headers.append("x-forwarded-for", value.parse().unwrap());
            }
            visitor_address(Some(ip(peer)), &headers).to_string()
        };
        // Behind the proxy, only what it appended counts.
        assert_eq!(find("10.0.1.5", &["203.0.113.7"]), "203.0.113.7");
        assert_eq!(find("10.0.1.5", &["198.51.100.4, 203.0.113.7"]), "203.0.113.7");
        assert_eq!(find("10.0.1.5", &["198.51.100.4", "203.0.113.7"]), "203.0.113.7");
        assert_eq!(find("::ffff:10.0.1.5", &["::ffff:203.0.113.7"]), "203.0.113.7");
        // Straight from the internet, the header is just what the visitor wrote.
        assert_eq!(find("203.0.113.7", &["198.51.100.4"]), "203.0.113.7");
        assert_eq!(find("10.0.1.5", &[]), "10.0.1.5");
        assert_eq!(find("10.0.1.5", &["unknown"]), "10.0.1.5");
        // Two addresses of the same IPv6 network are one visitor.
        assert_eq!(find("10.0.1.5", &["2001:db8:1:2:aaaa::1"]), find("10.0.1.5", &["2001:db8:1:2:bbbb::2"]));
        assert_ne!(find("10.0.1.5", &["2001:db8:1:2::1"]), find("10.0.1.5", &["2001:db8:1:3::1"]));
    }
}
