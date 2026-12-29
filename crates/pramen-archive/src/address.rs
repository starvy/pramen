//! Addresses of images, and which of them may be asked.

use std::{
    fmt,
    net::{IpAddr, Ipv4Addr},
    str::FromStr,
};

use ureq::{
    config::Config,
    http::Uri,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::NextTimeout,
    },
};

use crate::{Error, Result};

/// A complete `http` or `https` address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    uri: Uri,
    host: String,
}

impl Address {
    pub(crate) fn uri(&self) -> &Uri {
        &self.uri
    }

    /// The name under which requests are counted: in lower case and without the port.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Where a `Location` header of this address leads.
    pub(crate) fn join(&self, location: &str) -> Result<Self> {
        let scheme = self.uri.scheme_str().unwrap_or("https");
        let authority = self.uri.authority().map_or("", |a| a.as_str());
        let is_scheme = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric());
        if location.split_once(':').is_some_and(|(s, _)| is_scheme(s)) {
            location.parse()
        } else if location.starts_with("//") {
            format!("{scheme}:{location}").parse()
        } else if location.starts_with('/') {
            format!("{scheme}://{authority}{location}").parse()
        } else {
            let path = self.uri.path();
            let folder = if location.starts_with('?') {
                path
            } else {
                &path[..=path.rfind('/').unwrap_or(0)]
            };
            format!("{scheme}://{authority}{folder}{location}").parse()
        }
    }
}

impl FromStr for Address {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let bad = |problem: &str| Error::Address {
            address: text.to_owned(),
            problem: problem.to_owned(),
        };
        let uri = text
            .parse::<Uri>()
            .ok()
            .filter(|uri| matches!(uri.scheme_str(), Some("http" | "https")))
            .ok_or_else(|| {
                bad("use the full address of the image, with https:// or http://, and %XX for spaces and special characters")
            })?;
        if uri.authority().is_some_and(|a| a.as_str().contains('@')) {
            return Err(bad("user names and passwords are not sent"));
        }
        let host = uri
            .host()
            .and_then(host_name)
            .ok_or_else(|| bad("it needs a host such as `images.example.org`"))?;
        Ok(Self { uri, host })
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.uri.fmt(f)
    }
}

/// The one spelling of a host that names its state files, if `text` is a host at all.
pub(crate) fn host_name(text: &str) -> Option<String> {
    let host = text.strip_suffix('.').unwrap_or(text);
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_');
    (!host.is_empty() && host.bytes().all(plain)).then(|| host.to_ascii_lowercase())
}

/// Looks hosts up and refuses those that are not on the public internet.
///
/// The connection goes to exactly the addresses checked here, so a name cannot change its meaning in between.
#[derive(Debug)]
pub(crate) struct PublicOnly {
    pub loopback: bool,
}

impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let found = DefaultResolver::default()
            .resolve(uri, config, timeout)
            // Nothing was sent, so this must not count as a failure of the host.
            .map_err(|_| ureq::Error::HostNotFound)?;
        let allowed = |ip: IpAddr| is_public(ip) || (self.loopback && ip.is_loopback());
        if let Some(inside) = found.iter().find(|a| !allowed(a.ip())) {
            return Err(ureq::Error::Other(Box::new(Error::Address {
                address: uri.to_string(),
                problem: format!(
                    "{} is this computer or inside a private network; only public archives are asked",
                    inside.ip()
                ),
            })));
        }
        Ok(found)
    }
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            let reserved = a == 0
                || a >= 240
                || (a == 100 && b & 0xC0 == 64)
                || (a == 198 && b & 0xFE == 18)
                || [a, b, c] == [192, 0, 0];
            !(reserved
                || ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_multicast())
        }
        IpAddr::V6(ip) => match ip.segments() {
            // IPv4 in disguise: mapped, translated and tunnelled.
            [0, 0, 0, 0, 0, 0xFFFF, high, low]
            | [0x64, 0xFF9B, 0, 0, 0, 0, high, low]
            | [0x2002, high, low, ..] => {
                let bits = (u32::from(high) << 16) | u32::from(low);
                is_public(Ipv4Addr::from_bits(bits).into())
            }
            [first, ..] => first & 0xE000 == 0x2000,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_web_addresses() {
        let address: Address = "https://Images.Example.org.:8080/a?b=c".parse().unwrap();
        assert_eq!(address.host(), "images.example.org");
        for bad in [
            "",
            "example.org/a.jpg",
            "/a.jpg",
            "file:///etc/passwd",
            "ftp://example.org/a",
            "https://user:secret@example.org/a",
            "https://[::1]/a",
            "https://example.org/a b",
        ] {
            assert!(bad.parse::<Address>().is_err(), "{bad}");
        }
    }

    #[test]
    fn redirects_may_be_relative() {
        let from: Address = "https://a.test/x/y?z".parse().unwrap();
        for (location, expected) in [
            ("http://b.test/c", "http://b.test/c"),
            ("//b.test/c", "https://b.test/c"),
            ("/c?to=https://d", "https://a.test/c?to=https://d"),
            ("c", "https://a.test/x/c"),
            ("?c", "https://a.test/x/y?c"),
        ] {
            assert_eq!(from.join(location).unwrap().to_string(), expected);
        }
        assert!(from.join("file:///etc/passwd").is_err());
    }

    #[test]
    fn addresses_inside_a_network_are_not_public() {
        for inside in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "64:ff9b::10.0.0.1",
            "2002:7f00:1::",
        ] {
            assert!(!is_public(inside.parse().unwrap()), "{inside}");
        }
        for public in ["8.8.8.8", "172.32.0.1", "2606:4700::1", "64:ff9b::8.8.8.8"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }
}
