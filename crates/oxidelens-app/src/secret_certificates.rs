//! X.509 certificates found in the data of a Secret.
//!
//! Lens parses the PEM blocks of a secret in the main process and renders a
//! summary of each certificate in the secret drawer. The shell answers the same
//! renderer channel from Rust, so opening a secret that holds a certificate
//! shows it instead of failing the view.
//!
//! Only the certificate blocks cross the bridge: a private key or any other
//! value next to a certificate never leaves the renderer, and only the fields
//! the drawer displays come back.

use serde::{Deserialize, Serialize};
use x509_parser::{
    certificate::X509Certificate,
    extensions::{GeneralName, ParsedExtension},
    objects::{oid_registry, oid2abbrev},
    pem::parse_x509_pem,
};

/// The PEM certificate blocks found under one key of a secret's data.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretCertificateBlocks {
    /// Key the blocks were found under.
    pub key: String,
    /// The `-----BEGIN CERTIFICATE-----` blocks of the value, in order.
    #[serde(default)]
    pub pems: Vec<String>,
}

/// What the secret details show of one certificate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CertificateInfo {
    /// Common name of the subject, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub common_name: Option<String>,
    /// Organization of the subject, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    /// Common name of the issuer, or the issuer's distinguished name.
    pub issuer: String,
    /// DNS names of the subject alternative name extension.
    pub dns_names: Vec<String>,
    /// IP addresses of the subject alternative name extension.
    pub ip_addresses: Vec<String>,
    /// Serial number as hex, the way OpenSSL and the browsers print it.
    pub serial_number: String,
    /// Start of the validity period, in epoch milliseconds.
    pub not_before: i64,
    /// End of the validity period, in epoch milliseconds.
    pub not_after: i64,
}

/// The certificates read under one key, in the order of the blocks, without
/// the blocks that failed to parse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretKeyCertificates {
    /// Key the certificates were found under.
    pub key: String,
    /// The certificates of that key, in the order of the blocks.
    pub certificates: Vec<CertificateInfo>,
}

/// Reads every PEM certificate of every key.
///
/// A block that does not parse is skipped so that one broken entry cannot hide
/// the certificates next to it; a key none of whose blocks parse is left out.
#[must_use]
pub fn parse_secret_certificates(blocks: &[SecretCertificateBlocks]) -> Vec<SecretKeyCertificates> {
    blocks
        .iter()
        .filter_map(|block| {
            let certificates = block
                .pems
                .iter()
                .filter_map(|pem| parse_certificate(pem))
                .collect::<Vec<_>>();

            (!certificates.is_empty()).then(|| SecretKeyCertificates {
                key: block.key.clone(),
                certificates,
            })
        })
        .collect()
}

/// Reads one PEM certificate, or returns `None` when it does not parse.
fn parse_certificate(pem: &str) -> Option<CertificateInfo> {
    let (_, pem) = parse_x509_pem(pem.as_bytes()).ok()?;
    let certificate = pem.parse_x509().ok()?;
    let subject = certificate.subject();
    let issuer = certificate.issuer();
    let (dns_names, ip_addresses) = subject_alt_names(&certificate);

    Some(CertificateInfo {
        common_name: first_attribute(subject.iter_common_name()),
        organization: first_attribute(subject.iter_organization()),
        issuer: first_attribute(issuer.iter_common_name())
            .unwrap_or_else(|| distinguished_name(&certificate)),
        dns_names,
        ip_addresses,
        serial_number: serial_number(&certificate),
        not_before: certificate
            .validity()
            .not_before
            .to_datetime()
            .unix_timestamp()
            * 1000,
        not_after: certificate
            .validity()
            .not_after
            .to_datetime()
            .unix_timestamp()
            * 1000,
    })
}

/// The first value of one of the subject or issuer attributes, as text.
fn first_attribute<'a>(
    attributes: impl Iterator<Item = &'a x509_parser::x509::AttributeTypeAndValue<'a>>,
) -> Option<String> {
    attributes
        .filter_map(|attribute| attribute.as_str().ok())
        .next()
        .map(str::to_owned)
}

/// The issuer's distinguished name in the `CN=…, O=…` form.
fn distinguished_name(certificate: &X509Certificate<'_>) -> String {
    let mut parts = Vec::new();

    for rdn in certificate.issuer().iter() {
        for attribute in rdn.iter() {
            if let Ok(value) = attribute.as_str() {
                let name = oid2abbrev(attribute.attr_type(), oid_registry()).unwrap_or("OID");
                parts.push(format!("{name}={value}"));
            }
        }
    }

    parts.join(", ")
}

/// The DNS names and IP addresses of the subject alternative name extension.
fn subject_alt_names(certificate: &X509Certificate<'_>) -> (Vec<String>, Vec<String>) {
    let mut dns_names = Vec::new();
    let mut ip_addresses = Vec::new();

    for extension in certificate.extensions().iter() {
        let ParsedExtension::SubjectAlternativeName(alternative_name) =
            extension.parsed_extension()
        else {
            continue;
        };

        for name in &alternative_name.general_names {
            match name {
                GeneralName::DNSName(name) => dns_names.push((*name).to_owned()),
                GeneralName::IPAddress(bytes) => {
                    if let Some(address) = format_ip_address(bytes) {
                        ip_addresses.push(address);
                    }
                }
                _ => {}
            }
        }
    }

    (dns_names, ip_addresses)
}

/// Formats the four or sixteen bytes of a `GeneralName` IP address, the way
/// Node's `X509Certificate` prints it.
fn format_ip_address(bytes: &[u8]) -> Option<String> {
    match bytes {
        [a, b, c, d] => Some(std::net::Ipv4Addr::new(*a, *b, *c, *d).to_string()),
        _ => <[u8; 16]>::try_from(bytes)
            .ok()
            .map(|octets| std::net::Ipv6Addr::from(octets).to_string()),
    }
}

/// The serial number as uppercase hex without a DER sign byte, the way
/// `X509Certificate.serialNumber` prints it.
fn serial_number(certificate: &X509Certificate<'_>) -> String {
    let bytes = certificate.raw_serial();
    let start = bytes
        .iter()
        .position(|byte| *byte != 0)
        .unwrap_or(bytes.len().saturating_sub(1));
    let significant = bytes.get(start..).unwrap_or(bytes);

    if significant.is_empty() {
        return "00".to_owned();
    }

    significant.iter().fold(
        String::with_capacity(significant.len() * 2),
        |mut hex, byte| {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02X}");
            hex
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A self-signed certificate for `test.example` with two DNS names and an
    /// IP address, generated with openssl for these tests.
    const CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\n\
MIIDRTCCAi2gAwIBAgIUZTTPnhs9YuqVe8VFSBeebx45q5owDQYJKoZIhvcNAQEL\n\
BQAwKjEVMBMGA1UEAwwMdGVzdC5leGFtcGxlMREwDwYDVQQKDAhUZXN0IE9yZzAe\n\
Fw0yNjEyMDIwOTQ4NDZaFw0zNjExMjkwOTQ4NDZaMCoxFTATBgNVBAMMDHRlc3Qu\n\
ZXhhbXBsZTERMA8GA1UECgwIVGVzdCBPcmcwggEiMA0GCSqGSIb3DQEBAQUAA4IB\n\
DwAwggEKAoIBAQDGxaZymDr0isvZ24v3xo9SzZADltC5vMyzJ+94OR9sdhfPw7q+\n\
2Zp7aUguT89Av82iBwoRKiUQMWpe/pevP/DuAgEPbCnnB2N3/nUWXZHFxK8L3Bxv\n\
WqsgJ2sAB7TsTdPhdiC96iijqi5UuOF2ZaSQbSNEvu9cNV9NAMZ3cKTy42oXyA1A\n\
i4BH3PAXLf/hNfEAa9ILK2BeMnX+enQUv95d3IIFDc5rSWYn9hBaS+Ny2oTysZwM\n\
eBJxrAmP2mZy3nnEh0DBBkMSEfkIkACUwXd02ayHtUNAS6AdrULN9KIwFnGHOgKf\n\
lM8szB8jnJmcxw8cVSDBYleQMcos/KF6TUcFAgMBAAGjYzBhMB0GA1UdDgQWBBTS\n\
g+yafAMz9NwE3GOiMv2uGHcvzjAPBgNVHRMBAf8EBTADAQH/MC8GA1UdEQQoMCaC\n\
DHRlc3QuZXhhbXBsZYIQd3d3LnRlc3QuZXhhbXBsZYcEfwAAATANBgkqhkiG9w0B\n\
AQsFAAOCAQEAewJW0u9tU5u1aVin911XNjthLw8bjSwvV01vTrfLgHn6VAxDGdC3\n\
MkGrqU0VMlCPmDAmItFiFAU4lrpg3ZCvNp5VzAvWif18quXbCVUo7NdzqHgpXmtz\n\
DUuhBnVBIgvHFi2mog2J6ksx3N5b4DoZEU6uNQELuFp4JLIm96upHIMtIrZQRG0M\n\
y2/WYyAFqJn+9ir0vzKfJ/tvjqzI6mx7DN18EG/U+ysZrOTmDcTbL73+acFTZ/qY\n\
vmnK2STXRCarJDfnYz2tTvcTeng4ZOV+4pWHoDtkKj5Vl+ajzeGuuCFqId6lv7Fa\n\
j77ksLFRhzxOgTY/TO8FDAOZQh3qJLNyIA==\n\
-----END CERTIFICATE-----\n";

    #[test]
    fn reads_the_summary_of_a_certificate() {
        let blocks = vec![SecretCertificateBlocks {
            key: "tls.crt".to_owned(),
            pems: vec![CERTIFICATE.to_owned()],
        }];

        let parsed = parse_secret_certificates(&blocks);

        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].key, "tls.crt");

        let certificate = &parsed[0].certificates[0];

        assert_eq!(certificate.common_name.as_deref(), Some("test.example"));
        assert_eq!(certificate.organization.as_deref(), Some("Test Org"));
        assert_eq!(certificate.issuer, "test.example");
        assert_eq!(
            certificate.serial_number,
            "6534CF9E1B3D62EA957BC54548179E6F1E39AB9A"
        );
        assert_eq!(certificate.dns_names, ["test.example", "www.test.example"]);
        assert_eq!(certificate.ip_addresses, ["127.0.0.1"]);
        assert_eq!(
            certificate.not_after - certificate.not_before,
            315_360_000_000
        );
    }

    #[test]
    fn skips_blocks_that_are_not_certificates() {
        let blocks = vec![SecretCertificateBlocks {
            key: "tls.crt".to_owned(),
            pems: vec!["not a certificate".to_owned(), CERTIFICATE.to_owned()],
        }];

        let parsed = parse_secret_certificates(&blocks);

        assert_eq!(parsed[0].certificates.len(), 1);
    }

    #[test]
    fn leaves_out_keys_without_a_parsable_certificate() {
        let blocks = vec![SecretCertificateBlocks {
            key: "tls.crt".to_owned(),
            pems: vec!["not a certificate".to_owned()],
        }];

        assert!(parse_secret_certificates(&blocks).is_empty());
    }
}
