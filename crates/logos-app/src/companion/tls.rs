//! HTTPS for the mobile companion: a certificate
//! authority of Logos's own, which the user installs on the phone once, and a server
//! certificate for this computer's address, signed by it.
//!
//! - The authority is made the first time the companion starts and kept in the app data folder
//!   (`companion-ca.key`, `companion-ca.der`). Its name constraints limit it to the private
//!   address ranges and to names under `.local`, so a phone that trusts it trusts nothing it
//!   could sign for a public site.
//! - The server certificate lives in memory only. It is made when the companion starts, and
//!   again when the computer's address changes or the certificate nears its end; it lasts 397
//!   days at most, within Apple's limit for server certificates.

use std::fmt;
use std::net::IpAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Datelike, NaiveDate};
use logos_api::connection::new_token;
use rcgen::{
    BasicConstraints, CertificateParams, CidrSubnet, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, GeneralSubtree, IsCa, Issuer, KeyPair, KeyUsagePurpose,
    NameConstraints, PublicKeyData, SanType, SerialNumber,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use sha2::{Digest, Sha256};

const CA_KEY: &str = "companion-ca.key";
const CA_CERT: &str = "companion-ca.der";
/// A server certificate's life, and when a new one is made before it ends.
const LEAF_DAYS: u64 = 397;
const LEAF_RENEW: Duration = Duration::from_secs(300 * 24 * 3600);
/// How often a handshake looks again at the computer's addresses.
const RECHECK: Duration = Duration::from_secs(30);

/// The addresses the server certificate names.
pub type Addresses = fn() -> Vec<IpAddr>;

/// The certificate authority: its key, and its certificate as the phone installs it.
pub struct Authority {
    key: KeyPair,
    der: Vec<u8>,
}

impl fmt::Debug for Authority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authority")
            .field("fingerprint", &self.fingerprint())
            .finish_non_exhaustive()
    }
}

/// What the authority may sign for: private, link-local, shared (100.64/10, used by Tailscale)
/// and loopback addresses, and names under `.local`.
fn permitted() -> Vec<GeneralSubtree> {
    let v4 = |a: [u8; 4], m: [u8; 4]| GeneralSubtree::IpAddress(CidrSubnet::V4(a, m));
    let v6 = |prefix: u8, bits: u8| {
        let mut a = [0u8; 16];
        a[0] = prefix;
        let mut m = [0u8; 16];
        m[0] = bits;
        GeneralSubtree::IpAddress(CidrSubnet::V6(a, m))
    };
    let mut loopback6 = [0u8; 16];
    loopback6[15] = 1;
    vec![
        v4([10, 0, 0, 0], [255, 0, 0, 0]),
        v4([172, 16, 0, 0], [255, 240, 0, 0]),
        v4([192, 168, 0, 0], [255, 255, 0, 0]),
        v4([169, 254, 0, 0], [255, 255, 0, 0]),
        v4([100, 64, 0, 0], [255, 192, 0, 0]),
        v4([127, 0, 0, 0], [255, 0, 0, 0]),
        v6(0xfc, 0xfe),
        v6(0xfe, 0xff),
        GeneralSubtree::IpAddress(CidrSubnet::V6(loopback6, [0xff; 16])),
        GeneralSubtree::DnsName("local".into()),
    ]
}

/// The authority's parameters. They follow from its key alone, so the issuer made after a
/// restart signs as the certificate the phone installed.
fn ca_params(key: &KeyPair) -> CertificateParams {
    let id: String = Sha256::digest(key.subject_public_key_info())
        .iter()
        .take(4)
        .map(|b| format!("{b:02X}"))
        .collect();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::OrganizationName, "Logos");
    dn.push(
        DnType::CommonName,
        format!("Logos companion on this computer ({id})"),
    );
    let mut p = CertificateParams::default();
    p.distinguished_name = dn;
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    p.name_constraints = Some(NameConstraints {
        permitted_subtrees: permitted(),
        excluded_subtrees: Vec::new(),
    });
    p.not_before = rcgen::date_time_ymd(2026, 1, 1);
    p.not_after = rcgen::date_time_ymd(2046, 1, 1);
    p
}

fn err(e: impl fmt::Display) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

impl Authority {
    /// The authority kept in `dir`, or a new one, saved there.
    pub fn load_or_make(dir: &Path) -> std::io::Result<Authority> {
        let (key_path, cert_path) = (dir.join(CA_KEY), dir.join(CA_CERT));
        if key_path.exists() && cert_path.exists() {
            let key = KeyPair::from_pem(&std::fs::read_to_string(&key_path)?).map_err(err)?;
            let der = std::fs::read(&cert_path)?;
            return Ok(Authority { key, der });
        }
        let key = KeyPair::generate().map_err(err)?;
        let der = ca_params(&key)
            .self_signed(&key)
            .map_err(err)?
            .der()
            .to_vec();
        std::fs::create_dir_all(dir)?;
        std::fs::write(&key_path, key.serialize_pem())?;
        std::fs::write(&cert_path, &der)?;
        Ok(Authority { key, der })
    }

    /// The certificate, DER-encoded, as the phone downloads it.
    pub fn der(&self) -> &[u8] {
        &self.der
    }

    /// The certificate's SHA-256 fingerprint, as phones show it: `AB:CD:...`.
    pub fn fingerprint(&self) -> String {
        Sha256::digest(&self.der)
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    }

    /// A server certificate for `addresses`, from yesterday for `LEAF_DAYS` days.
    pub fn leaf(&self, addresses: &[IpAddr]) -> std::io::Result<CertifiedKey> {
        let key = KeyPair::generate().map_err(err)?;
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, "Logos companion");
        let mut p = CertificateParams::default();
        p.distinguished_name = dn;
        p.subject_alt_names = addresses.iter().map(|a| SanType::IpAddress(*a)).collect();
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        p.use_authority_key_identifier_extension = true;
        let mut serial: Vec<u8> = new_token()
            .as_bytes()
            .chunks(2)
            .take(16)
            .filter_map(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())
            .collect();
        serial[0] &= 0x7f;
        p.serial_number = Some(SerialNumber::from_slice(&serial));
        let ymd = |d: NaiveDate| rcgen::date_time_ymd(d.year(), d.month() as u8, d.day() as u8);
        let today = chrono::Utc::now().date_naive();
        p.not_before = ymd(today - chrono::Days::new(1));
        p.not_after = ymd(today + chrono::Days::new(LEAF_DAYS - 1));
        let issuer = Issuer::new(ca_params(&self.key), &self.key);
        let cert = p.signed_by(&key, &issuer).map_err(err)?;
        let private = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
        let signing = rustls::crypto::ring::sign::any_supported_type(&private).map_err(err)?;
        Ok(CertifiedKey::new(
            vec![CertificateDer::from(cert.der().to_vec())],
            signing,
        ))
    }
}

struct Current {
    key: Arc<CertifiedKey>,
    addresses: Vec<IpAddr>,
    made: Instant,
    checked: Instant,
}

/// Gives each handshake the current server certificate, made again when the computer's
/// addresses are no longer all in it, or it is old.
pub struct Resolver {
    authority: Arc<Authority>,
    addresses: Addresses,
    current: Mutex<Current>,
}

impl fmt::Debug for Resolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resolver").finish_non_exhaustive()
    }
}

impl Resolver {
    pub fn new(authority: Arc<Authority>, addresses: Addresses) -> std::io::Result<Resolver> {
        let now = addresses();
        let key = Arc::new(authority.leaf(&now)?);
        Ok(Resolver {
            authority,
            addresses,
            current: Mutex::new(Current {
                key,
                addresses: now,
                made: Instant::now(),
                checked: Instant::now(),
            }),
        })
    }
}

impl ResolvesServerCert for Resolver {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let mut c = self.current.lock().unwrap();
        if c.checked.elapsed() >= RECHECK {
            c.checked = Instant::now();
            let now = (self.addresses)();
            let moved = now.iter().any(|a| !c.addresses.contains(a));
            if (moved || c.made.elapsed() >= LEAF_RENEW)
                && let Ok(key) = self.authority.leaf(&now)
            {
                c.key = Arc::new(key);
                c.addresses = now;
                c.made = Instant::now();
            }
        }
        Some(c.key.clone())
    }
}

/// The TLS settings for the companion's listener.
pub fn server_config(resolver: Resolver) -> std::io::Result<Arc<rustls::ServerConfig>> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(err)?
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(resolver));
    Ok(Arc::new(config))
}
