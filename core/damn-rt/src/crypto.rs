//! `crypto`: RSA keys and X.509 certificates, for a device's pairing (a
//! phone's lockdown service wants a root certificate, the host's, and one
//! made for the phone's own public key). The keys come from the `rsa` crate,
//! the certificates from `rcgen`, signed through ring as TLS is. Only
//! programs that use the module build them (the runtime's `crypto` feature).

use crate::value::*;

fn text(v: &V, k: &str) -> Option<String> {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(key, _)| key.as_ref() == k).map(|(_, v)| show(v)).filter(|t| !t.is_empty()),
        _ => None,
    }
}

fn number(v: &V, k: &str) -> Option<i64> {
    match v {
        V::Rec(r) => r.borrow().iter().find(|(key, _)| key.as_ref() == k).and_then(|(_, v)| match v {
            V::Int(n) => Some(*n),
            V::Float(f) => Some(*f as i64),
            _ => None,
        }),
        _ => None,
    }
}

fn yes(v: &V, k: &str) -> bool {
    match v {
        V::Rec(r) => r.borrow().iter().any(|(key, v)| key.as_ref() == k && matches!(v, V::Bool(true))),
        _ => false,
    }
}

pub fn call(name: &str, a: &[V]) -> Option<R> {
    let first = a.first().cloned().unwrap_or(V::Nil);
    if name == "randomBytes" {
        let n = match first {
            V::Int(n) => n,
            V::Float(f) => f as i64,
            _ => -1,
        };
        if !(0..=1 << 24).contains(&n) {
            return Some(panic(format!("crypto.randomBytes takes how many bytes, from 0 to 16777216, not {}", show(&first))));
        }
        return Some(match crate::host::secure_bytes(n as usize) {
            Ok(b) => Ok(list(b.into_iter().map(|x| V::Int(x as i64)).collect())),
            Err(e) => panic(format!("crypto.randomBytes: {}", e)),
        });
    }
    let got = match name {
        "rsaKeys" => rsa_keys(match first {
            V::Int(n) => n,
            V::Float(f) => f as i64,
            _ => 2048,
        }),
        "certificate" => certificate(&first),
        "verify" => {
            let bytes = |i: usize| crate::share::bytes_of(a.get(i).unwrap_or(&V::Nil));
            verify(&show(&first), &bytes(1), &bytes(2), &bytes(3)).map(V::Bool)
        }
        _ => return None,
    };
    Some(Ok(match got {
        Ok(v) => v,
        Err(e) => {
            write_err(&format!("crypto.{} failed: {}\n", name, e));
            if name == "verify" { V::Bool(false) } else { V::Nil }
        }
    }))
}

/// The key inside a SubjectPublicKeyInfo (DER): its BIT STRING's bytes
/// (an EC point, an Ed25519 key, or a PKCS#1 RSA key).
pub(crate) fn spki_key(der: &[u8]) -> Option<&[u8]> {
    // One DER element at `at`: its tag, and where its content starts and ends.
    fn element(d: &[u8], at: usize) -> Option<(u8, usize, usize)> {
        let tag = *d.get(at)?;
        let first = *d.get(at + 1)? as usize;
        let (len, start) = if first < 0x80 {
            (first, at + 2)
        } else {
            let n = first & 0x7f;
            if n == 0 || n > 4 {
                return None;
            }
            let mut len = 0usize;
            for i in 0..n {
                len = len * 256 + *d.get(at + 2 + i)? as usize;
            }
            (len, at + 2 + n)
        };
        (start + len <= d.len()).then_some((tag, start, start + len))
    }
    let (tag, start, end) = element(der, 0)?;
    if tag != 0x30 || end != der.len() {
        return None;
    }
    let (alg, _, after) = element(der, start)?;
    let (bits, from, to) = element(der, after)?;
    (alg == 0x30 && bits == 0x03 && to > from && der[from] == 0).then(|| &der[from + 1..to])
}

/// Whether `signature` is `key`'s (a SubjectPublicKeyInfo, DER) over
/// `data`: "ES256" (ECDSA P-256 with SHA-256, the signature in DER, as
/// WebAuthn gives it), "RS256" (RSA PKCS#1 v1.5 with SHA-256) or "EdDSA"
/// (Ed25519).
#[cfg(feature = "crypto")]
fn verify(alg: &str, key: &[u8], data: &[u8], signature: &[u8]) -> Result<bool, String> {
    use ring::signature;
    let Some(raw) = spki_key(key) else { return Err("the key isn't a public key (SubjectPublicKeyInfo, DER)".into()) };
    let kind: &dyn signature::VerificationAlgorithm = match alg {
        "ES256" => &signature::ECDSA_P256_SHA256_ASN1,
        "RS256" => &signature::RSA_PKCS1_2048_8192_SHA256,
        "EdDSA" | "Ed25519" => &signature::ED25519,
        other => return Err(format!("there's no algorithm {:?}: give \"ES256\", \"RS256\" or \"EdDSA\"", other)),
    };
    Ok(signature::UnparsedPublicKey::new(kind, raw).verify(data, signature).is_ok())
}

#[cfg(not(feature = "crypto"))]
fn verify(_alg: &str, _key: &[u8], _data: &[u8], _signature: &[u8]) -> Result<bool, String> {
    Err("this program was built without crypto".into())
}

/// A new RSA key: {private (PKCS#8 PEM), public (SubjectPublicKeyInfo PEM),
/// publicRsa (PKCS#1 PEM, "RSA PUBLIC KEY", as a phone's pairing writes it)}.
#[cfg(feature = "crypto")]
fn rsa_keys(bits: i64) -> Result<V, String> {
    use rsa::pkcs1::EncodeRsaPublicKey;
    use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
    if !(1024..=8192).contains(&bits) {
        return Err(format!("a key of {} bits: give 1024 to 8192 (2048 is usual)", bits));
    }
    let key = rsa::RsaPrivateKey::new_with_exp(&mut getrandom::SysRng, bits as usize, rsa::BoxedUint::from(65537u32)).map_err(|e| e.to_string())?;
    let public = key.to_public_key();
    Ok(rec(vec![
        ("private", string(key.to_pkcs8_pem(LineEnding::LF).map_err(|e| e.to_string())?.to_string())),
        ("public", string(public.to_public_key_pem(LineEnding::LF).map_err(|e| e.to_string())?)),
        ("publicRsa", string(public.to_pkcs1_pem(LineEnding::LF).map_err(|e| e.to_string())?)),
    ]))
}

/// Someone else's RSA public key (a phone's), to make a certificate for.
#[cfg(feature = "crypto")]
struct TheirKey(Vec<u8>);

#[cfg(feature = "crypto")]
impl rcgen::PublicKeyData for TheirKey {
    fn der_bytes(&self) -> &[u8] {
        &self.0
    }
    fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
        &rcgen::PKCS_RSA_SHA256
    }
}

/// Today's date, and a number of days from it, as (year, month, day).
fn date(days_from_today: i64) -> (i32, u8, u8) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // Days since 1970-01-01 to a calendar date (Howard Hinnant's method).
    let z = now / 86400 + days_from_today + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
    (year, month, day)
}

/// A certificate (PEM), signed by `key` (PKCS#8 PEM): for `publicKey` when
/// it's given (PEM, PKCS#1 or SubjectPublicKeyInfo), else for `key` itself
/// (self-signed). `name` is its subject's common name and `issuer` the
/// signer's (the same as the root's `name`); `ca: true` lets it sign others;
/// `days` it's good for (ten years if left out); `serial` its number.
#[cfg(feature = "crypto")]
fn certificate(opts: &V) -> Result<V, String> {
    use rcgen::{BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose, SerialNumber};
    let signer = KeyPair::from_pem(&text(opts, "key").ok_or("it needs the signer's private key as `key` (PEM)")?).map_err(|e| format!("its key: {}", e))?;
    let named = |n: Option<String>| {
        let mut dn = DistinguishedName::new();
        if let Some(n) = n {
            dn.push(DnType::CommonName, n);
        }
        dn
    };
    let mut params = CertificateParams::default();
    params.distinguished_name = named(text(opts, "name"));
    let ca = yes(opts, "ca");
    params.is_ca = if ca { IsCa::Ca(BasicConstraints::Unconstrained) } else { IsCa::ExplicitNoCa };
    params.key_usages = if ca {
        vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign, KeyUsagePurpose::DigitalSignature]
    } else {
        vec![KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::KeyEncipherment]
    };
    let (y, m, d) = date(-1);
    params.not_before = rcgen::date_time_ymd(y, m, d);
    let (y, m, d) = date(number(opts, "days").unwrap_or(3650).max(1));
    params.not_after = rcgen::date_time_ymd(y, m, d);
    if let Some(n) = number(opts, "serial") {
        params.serial_number = Some(SerialNumber::from(n.max(0) as u64));
    }
    let cert = match text(opts, "publicKey") {
        None => params.self_signed(&signer).map_err(|e| e.to_string())?,
        Some(pem) => {
            use rsa::pkcs1::{DecodeRsaPublicKey, EncodeRsaPublicKey};
            use rsa::pkcs8::DecodePublicKey;
            let theirs = rsa::RsaPublicKey::from_pkcs1_pem(pem.trim())
                .or_else(|_| rsa::RsaPublicKey::from_public_key_pem(pem.trim()))
                .map_err(|e| format!("its publicKey isn't an RSA public key: {}", e))?;
            let der = theirs.to_pkcs1_der().map_err(|e| e.to_string())?.as_bytes().to_vec();
            let mut issuer_params = CertificateParams::default();
            issuer_params.distinguished_name = named(text(opts, "issuer"));
            let issuer = Issuer::new(issuer_params, &signer);
            params.signed_by(&TheirKey(der), &issuer).map_err(|e| e.to_string())?
        }
    };
    Ok(string(cert.pem()))
}

#[cfg(not(feature = "crypto"))]
fn rsa_keys(_bits: i64) -> Result<V, String> {
    Err("this program was built without the crypto module".into())
}

#[cfg(not(feature = "crypto"))]
fn certificate(_opts: &V) -> Result<V, String> {
    Err("this program was built without the crypto module".into())
}
