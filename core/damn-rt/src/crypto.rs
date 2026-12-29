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
        _ => return None,
    };
    Some(Ok(match got {
        Ok(v) => v,
        Err(e) => {
            write_err(&format!("crypto.{} failed: {}\n", name, e));
            V::Nil
        }
    }))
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
