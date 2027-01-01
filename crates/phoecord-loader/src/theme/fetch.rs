//! Fetching a theme or an icon pack from a link the user gave.
//!
//! `https` only, redirects included, with a time limit and a size limit. The addresses a host
//! name stands for are checked as the connection is made, for the link and for every redirect:
//! one of this computer's or of the user's own network is refused, so a link cannot make PhoeCord
//! talk to a router or to a program on this PC. No cookies, no credentials, no proxy.

use super::link::LinkError;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// The longest a fetch takes.
const TIME: Duration = Duration::from_secs(30);
/// The most redirects followed (a release's file on GitHub has one).
const REDIRECTS: u32 = 4;
/// What an address of the user's own network is refused with, inside `ureq`'s error.
const REFUSED: &str = "phoecord: an address of this network";

/// Whether `ip` is an address on the internet, not one of this computer, its network or a
/// reserved range. Also the picture link check's (`super::is_picture_link`), so a background
/// picture is held to the same addresses a fetch is.
pub(crate) fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => public_v4(ip),
        IpAddr::V6(ip) => public_v6(ip),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || a == 0
        || a >= 240
        // Carrier NAT, protocol assignments, benchmarking.
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        // The deprecated 6to4 relay anycast range.
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (18..20).contains(&b)))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    // Addresses that stand for an IPv4 one: mapped, NAT64, 6to4.
    let v4 = |hi: u16, lo: u16| Ipv4Addr::from(u32::from(hi) << 16 | u32::from(lo));
    if let Some(ip) = ip.to_ipv4_mapped() {
        return public_v4(ip);
    }
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return public_v4(v4(s[6], s[7]));
    }
    if s[0] == 0x2002 {
        return public_v4(v4(s[1], s[2]));
    }
    // Global unicast is `2000::/3`. Inside it, `2001::/23` is special-use
    // (Teredo, benchmarking, AMT, ORCHID, …) and `2001:db8::/32` and
    // `3fff::/20` are documentation: none of them is a host on the internet.
    s[0] & 0xe000 == 0x2000
        && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
        && !(s[0] == 0x3fff && s[1] < 0x1000)
}

/// The system's names, without the addresses [`is_public`] refuses.
#[derive(Debug, Default)]
struct Public(DefaultResolver);

impl Resolver for Public {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        let mut public = self.empty();
        for addr in found.iter().filter(|a| is_public(a.ip())) {
            public.push(*addr);
        }
        if public.is_empty() {
            return Err(ureq::Error::Io(std::io::Error::other(REFUSED)));
        }
        Ok(public)
    }
}

/// The fetch's client: `https` only, no proxy from the environment, and TLS verified
/// against the operating system's trust store (the roots the browser uses) rather than
/// ureq's bundled Mozilla roots, which know nothing of a locally trusted interceptor
/// and refused such machines with `UnknownIssuer`. Verification is not weakened: a
/// certificate the OS does not trust is still refused.
fn config() -> Config {
    Config::builder()
        .https_only(true)
        .timeout_global(Some(TIME))
        .max_redirects(REDIRECTS)
        .proxy(None)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent("PhoeCord")
        .accept_encoding("identity")
        .build()
}

/// What `url` holds, at most `most` bytes.
pub fn get(url: &str, most: u64) -> Result<Vec<u8>, LinkError> {
    if !url.starts_with("https://") {
        return Err(LinkError::Link);
    }
    // No name and password in the link, whoever calls this: `normalize` refuses them, and a
    // caller that skipped it must not have credentials sent on its behalf. An address written
    // out is refused here too, before the resolver is asked; a name is the resolver's check.
    let authority = url[8..].split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(LinkError::Link);
    }
    let host = match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    if let Ok(ip) = host.parse::<IpAddr>()
        && !is_public(ip)
    {
        return Err(LinkError::Private);
    }
    let config = config();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), Public::default());
    let failed = |e: ureq::Error| match e {
        ureq::Error::Io(e) if e.to_string().contains(REFUSED) => LinkError::Private,
        ureq::Error::BodyExceedsLimit(_) => LinkError::TooBig(most),
        ureq::Error::StatusCode(code) => LinkError::Download(format!("HTTP {code}")),
        e => LinkError::Download(e.to_string()),
    };
    let mut answer = agent.get(url).call().map_err(failed)?;
    if answer.body().content_length().is_some_and(|n| n > most) {
        return Err(LinkError::TooBig(most));
    }
    answer
        .body_mut()
        .with_config()
        .limit(most)
        .read_to_vec()
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_the_users_network_are_not_public() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:192.168.1.1",
            "::ffff:127.0.0.1",
            "64:ff9b::10.0.0.1",
            "2002:7f00:1::",
            "2001:db8::1",
            "2001:2::1",
            "2001:20::1",
            "192.88.99.1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "185.199.108.133",
            "1.1.1.1",
            "172.32.0.1",
            "2606:50c0:8000::154",
            "::ffff:1.1.1.1",
            "64:ff9b::1.1.1.1",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    /// The names are the system's own, looked up on this computer: no connection is made.
    #[test]
    fn a_link_into_the_users_network_is_refused_before_a_connection() {
        for url in [
            "https://127.0.0.1:9/x.toml",
            "https://[::1]:9/x.toml",
            "https://192.168.0.1/x.toml",
        ] {
            assert_eq!(get(url, 10), Err(LinkError::Private), "{url}");
        }
        assert_eq!(get("http://1.1.1.1/x.toml", 10), Err(LinkError::Link));
        assert_eq!(
            get("https://me:pw@example.com/x.toml", 10),
            Err(LinkError::Link)
        );
    }

    #[test]
    fn a_theme_fetch_uses_the_os_trust_store_and_no_proxy() {
        let config = config();
        assert!(config.https_only());
        assert!(config.proxy().is_none());
        assert!(matches!(
            config.tls_config().root_certs(),
            ureq::tls::RootCerts::PlatformVerifier
        ));
    }
}
