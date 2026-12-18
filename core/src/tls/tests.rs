use super::{bundle, config, http_with, provider};
use crate::fixture::Test;
use rcgen::{
    BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose,
    date_time_ymd,
};
use rustls::{
    ClientConfig, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, pem::PemObject},
};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    thread,
    time::Duration,
};
use tungstenite::Connector;

#[test]
fn exact_public_certificates_and_all_or_nothing_loading() -> Test {
    let pem = bundle::PEM;
    let fingerprints = CertificateDer::pem_slice_iter(pem)
        .map(|r| r.map(|der| data_encoding::HEXLOWER.encode(&Sha256::digest(der))))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        fingerprints,
        [
            "d26d2d0231b7c39f92cc738512ba54103519e4405d68b5bd703e9788ca8ecf31",
            "bbbde2103e790b999ec62bd03cf625a5a2e7c316e10afe6a490eedead8b3fd9b",
            "2155785036c900dbb5f1bb2a1569c80c55595bd6bf94867a29bbddbc7d88a3f2",
        ]
    );
    assert!(bundle::load(pem).is_some());
    assert!(bundle::load(&pem[..pem.len() - 42]).is_none());
    assert!(bundle::load(&[pem, pem].concat()).is_none());
    let mut altered = pem.to_vec();
    altered[100] ^= 1;
    assert!(bundle::load(&altered).is_none());
    if let Ok(count) = std::env::var("MURMUR_TEST_EXTRA_CA_COUNT") {
        assert_eq!(super::EXTRA.len(), count.parse::<usize>()?);
        assert!(super::deployment_roots().is_some());
    }
    assert!(
        super::public_roots()
            .roots
            .starts_with(webpki_roots::TLS_SERVER_ROOTS)
    );
    Ok(())
}

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;
type Authority = Issuer<'static, KeyPair>;
const TIMEOUT: Duration = Duration::from_secs(5);

fn ca(
    parent: Option<&Authority>,
    expired: bool,
) -> TestResult<(CertificateDer<'static>, Authority)> {
    let key = KeyPair::generate()?;
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(u8::from(parent.is_none())));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
    if expired {
        params.not_after = date_time_ymd(2000, 1, 1);
    }
    // Both intermediate certificates deliberately have the same subject.
    params.distinguished_name.push(
        DnType::CommonName,
        if parent.is_some() { "Issuer" } else { "Root" },
    );
    let cert = if let Some(issuer) = parent {
        params.signed_by(&key, issuer)?
    } else {
        params.self_signed(&key)?
    };
    Ok((cert.into(), Issuer::new(params, key)))
}

fn server(
    issuer: &Authority,
    expired: bool,
    version: &'static rustls::SupportedProtocolVersion,
) -> TestResult<Arc<ServerConfig>> {
    let mut leaf = CertificateParams::new(vec!["chat.test".into()])?;
    if expired {
        leaf.not_after = date_time_ymd(2000, 1, 1);
    }
    let key = KeyPair::generate()?;
    // Only the leaf is sent. The client must supply the correct intermediate.
    Ok(Arc::new(
        ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[version])?
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.signed_by(&key, issuer)?.into()],
                PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )?,
    ))
}

fn serve(listener: &TcpListener, server: Arc<ServerConfig>, ws: bool) -> std::io::Result<bool> {
    let (tcp, _) = listener.accept()?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    let tls = ServerConnection::new(server).map_err(std::io::Error::other)?;
    let mut stream = StreamOwned::new(tls, tcp);
    if stream.conn.complete_io(&mut stream.sock).is_err() {
        return Ok(false);
    }
    if ws {
        return Ok(tungstenite::accept(stream).is_ok());
    }
    for line in BufReader::new(&mut stream).lines() {
        if line?.is_empty() {
            stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
            )?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn probe(
    tls: &ClientConfig,
    server: &Arc<ServerConfig>,
    host: &'static str,
    success: bool,
) -> Test {
    for ws in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let peer = Arc::clone(server);
        let task = thread::spawn(move || serve(&listener, peer, ws));
        let origin = format!("{host}:{}", addr.port());
        let accepted = if ws {
            let socket = TcpStream::connect_timeout(&addr, TIMEOUT)?;
            socket.set_read_timeout(Some(TIMEOUT))?;
            let connector = Connector::Rustls(Arc::new(tls.clone()));
            tungstenite::client_tls_with_config(
                format!("wss://{origin}/api/v4/websocket"),
                socket,
                None,
                Some(connector),
            )
            .is_ok()
        } else {
            let response = http_with(tls.clone())
                .no_proxy()
                .resolve(host, addr)
                .timeout(TIMEOUT)
                .build()?
                .get(format!("https://{origin}/api/v4/users/me"))
                .send();
            match response {
                Ok(row) => row.text()? == "OK",
                Err(e) if e.is_connect() => {
                    let failure = crate::auth::Failure::connection(e);
                    assert_eq!(
                        failure.summary, "TLS certificate verification failed.",
                        "{failure:?}"
                    );
                    assert!(failure.details.contains("certificate"), "{failure:?}");
                    assert!(!failure.details.contains("/users/me"));
                    false
                }
                Err(e) => return Err(e.into()),
            }
        };
        assert_eq!(accepted, success, "host={host} ws={ws}");
        assert_eq!(task.join().map_err(|_| "TLS server stopped")??, success);
    }
    Ok(())
}

#[test]
fn https_and_wss_complete_chains_but_enforce_name_time_and_signatures() -> Test {
    let (root, parent) = ca(None, false)?;
    let (first, a) = ca(Some(&parent), false)?;
    let (second, b) = ca(Some(&parent), false)?;
    let tls =
        Arc::new(bundle::Chain::new(root.clone(), [first.clone(), second]).ok_or("test issuer")?)
            .config()?;
    let one = server(&a, false, &rustls::version::TLS12)?;
    let two = server(&b, false, &rustls::version::TLS13)?;
    probe(&config()?, &one, "chat.test", false)?;
    probe(&tls, &one, "chat.test", true)?;
    probe(&tls, &two, "chat.test", true)?;
    probe(&tls, &two, "wrong.test", false)?;
    probe(
        &tls,
        &server(&a, true, &rustls::version::TLS13)?,
        "chat.test",
        false,
    )?;
    let (expired, old) = ca(Some(&parent), true)?;
    let tls = Arc::new(bundle::Chain::new(root, [first, expired]).ok_or("issuer")?).config()?;
    probe(
        &tls,
        &server(&old, false, &rustls::version::TLS13)?,
        "chat.test",
        false,
    )?;
    // An issuer with the right name but an unrecognized signing key cannot issue for this server.
    probe(&tls, &two, "chat.test", false)?;
    Ok(())
}
