//! Short-lived credentials for an isolated Chromium profile. Never persist the CA key.
use std::{
    error::Error,
    fs::OpenOptions,
    io::Write,
    path::Path,
    time::{Duration, SystemTime},
};

use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};

pub fn generate(directory: &Path) -> Result<(), Box<dyn Error>> {
    let now = SystemTime::now();
    let mut root = CertificateParams::default();
    root.not_before = (now - Duration::from_mins(5)).into();
    root.not_after = (now + Duration::from_hours(1)).into();
    root.distinguished_name
        .push(DnType::CommonName, "OurPanel disposable test CA");
    root.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    root.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let authority = KeyPair::generate()?;
    let certificate = root.self_signed(&authority)?;

    let mut server = CertificateParams::new(vec![
        "lan.panel.test".into(),
        "remote.panel.test".into(),
        "proxy.panel.test".into(),
    ])?;
    server.not_before = root.not_before;
    server.not_after = root.not_after;
    server.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let key = KeyPair::generate()?;
    let leaf = server.signed_by(&key, &Issuer::new(root, authority))?;

    // Restrict the files even if invoked outside the browser's private temporary home.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    for (name, pem) in [
        ("ca.pem", certificate.pem()),
        ("server.pem", leaf.pem()),
        ("server.key", key.serialize_pem()),
    ] {
        options
            .open(directory.join(name))?
            .write_all(pem.as_bytes())?;
    }
    Ok(())
}
