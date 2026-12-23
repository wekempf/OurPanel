use super::{Bootstrap, Error, PublicCa, Transport, vacant};
use crate::adapters::bootstrap::Credentials;
use aws_lc_rs::digest::{SHA256, digest};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, PublicKeyData,
};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    time::{Duration, SystemTime},
};
use x509_parser::prelude::{FromDer, X509Certificate};

const LEAF: Duration = Duration::from_hours(24 * 90);
fn io_error(error: io::Error) -> Error {
    Error::Certificate(error.kind())
}
fn crypto<T>(_: T) -> Error {
    Error::InvalidCertificate
}
fn files(settings: &Bootstrap) -> Result<(&Credentials, &Path), Error> {
    let Transport::Https(files) = &settings.lan.transport else {
        return Err(Error::LocalCaConfiguration);
    };
    let ca = files.ca.as_deref().ok_or(Error::LocalCaConfiguration)?;
    Ok((files, ca))
}
fn write(path: &Path, content: &str) -> Result<(), Error> {
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(io_error)?;
    file.write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(io_error)
}
fn read(path: &Path) -> Result<String, Error> {
    if !path.symlink_metadata().map_err(io_error)?.is_file() {
        return Err(Error::InvalidCertificate);
    }
    let mut pem = String::new();
    fs::File::open(path)
        .map_err(io_error)?
        .take(65537)
        .read_to_string(&mut pem)
        .map_err(io_error)?;
    if pem.len() > 65536 {
        return Err(Error::InvalidCertificate);
    }
    Ok(pem)
}
pub(super) fn fingerprint(der: &[u8]) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes.copy_from_slice(digest(&SHA256, der).as_ref());
    bytes
}
fn public(der: Vec<u8>) -> PublicCa {
    let fingerprint = fingerprint(&der)
        .map(|byte| format!("{byte:02X}"))
        .join(":");
    PublicCa { der, fingerprint }
}
fn root(settings: &Bootstrap) -> Result<Vec<u8>, Error> {
    let pem = read(files(settings)?.1)?;
    let (rest, cert) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).map_err(crypto)?;
    if !rest.iter().all(u8::is_ascii_whitespace) || cert.label != "CERTIFICATE" {
        return Err(Error::InvalidCertificate);
    }
    Ok(cert.contents)
}
pub(super) fn load(settings: &Bootstrap, expected: [u8; 32]) -> Result<PublicCa, Error> {
    let der = root(settings)?;
    if fingerprint(&der) != expected {
        return Err(Error::InvalidCertificate);
    }
    Ok(public(der))
}
fn leaf(
    settings: &Bootstrap,
    issuer: &Issuer<'_, impl rcgen::SigningKey>,
    key: &KeyPair,
) -> Result<String, Error> {
    let names = settings
        .lan
        .origins
        .iter()
        .map(|origin| match &origin.host {
            url::Host::Ipv6(ip) => ip.to_string(),
            host => host.to_string(),
        })
        .collect::<Vec<_>>();
    let mut params = CertificateParams::new(names).map_err(crypto)?;
    let now = SystemTime::now();
    params.not_before = (now - Duration::from_mins(5)).into();
    params.not_after = (now + LEAF).into();
    params
        .distinguished_name
        .push(DnType::CommonName, "OurPanel");
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    Ok(params.signed_by(key, issuer).map_err(crypto)?.pem())
}

pub(super) fn preflight(settings: &Bootstrap, signer: &Path) -> Result<(), Error> {
    let (paths, ca) = files(settings)?;
    let targets = [signer, ca, &paths.key, &paths.certificate];
    for (index, path) in targets.iter().enumerate() {
        if targets[..index].contains(path) {
            return Err(Error::LocalCaConfiguration);
        }
        vacant(path).map_err(Error::Certificate)?;
    }
    Ok(())
}

pub(super) fn create(settings: &Bootstrap, signer: &Path) -> Result<PublicCa, Error> {
    let (paths, ca) = files(settings)?;
    let mut params = CertificateParams::default();
    let now = SystemTime::now();
    params.not_before = (now - Duration::from_mins(5)).into();
    params.not_after = (now + Duration::from_hours(365 * 24 * 10)).into();
    params
        .distinguished_name
        .push(DnType::CommonName, "OurPanel local CA");
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let authority = KeyPair::generate().map_err(crypto)?;
    let root = params.self_signed(&authority).map_err(crypto)?;
    let key = KeyPair::generate().map_err(crypto)?;
    let cert = leaf(settings, &Issuer::new(params, &authority), &key)?;
    write(signer, &authority.serialize_pem())?;
    write(ca, &root.pem())?;
    write(&paths.key, &key.serialize_pem())?;
    write(&paths.certificate, &cert)?;
    Ok(public(root.der().to_vec()))
}

pub(super) fn renew(settings: &Bootstrap, signer: &Path) -> Result<(), Error> {
    let (paths, _) = files(settings)?;
    let der = root(settings)?;
    let (_, ca) = X509Certificate::from_der(&der).map_err(crypto)?;
    let authority = KeyPair::from_pem(&read(signer)?).map_err(crypto)?;
    if ca.public_key().raw != authority.subject_public_key_info()
        || !ca.is_ca()
        || !ca.validity().is_valid()
        || ca
            .validity()
            .time_to_expiration()
            .is_none_or(|duration| duration.whole_seconds() < LEAF.as_secs() as i64)
    {
        return Err(Error::InvalidCertificate);
    }
    let key = KeyPair::from_pem(&read(&paths.key)?).map_err(crypto)?;
    let previous = read(&paths.certificate)?;
    let (_, pem) = x509_parser::pem::parse_x509_pem(previous.as_bytes()).map_err(crypto)?;
    let (_, leaf_cert) = X509Certificate::from_der(&pem.contents).map_err(crypto)?;
    if leaf_cert.is_ca()
        || leaf_cert.public_key().raw != key.subject_public_key_info()
        || leaf_cert.issuer() != ca.subject()
        || key.subject_public_key_info() == authority.subject_public_key_info()
    {
        return Err(Error::InvalidCertificate);
    }
    let issuer = Issuer::from_ca_cert_der(&der.into(), authority).map_err(crypto)?;
    let cert = leaf(settings, &issuer, &key)?;
    let replacement = paths
        .certificate
        .with_file_name(format!(".ourpanel-{}.tmp", uuid::Uuid::new_v4()));
    write(&replacement, &cert)?;
    fs::rename(replacement, &paths.certificate).map_err(io_error)
}
