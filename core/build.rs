//! Validate deployment CAs at build time. Never ship input file paths or keys.
use std::{env, error::Error, fmt::Write, fs, path::PathBuf};
use x509_parser::{parse_x509_certificate, pem::parse_x509_pem};

const VARIABLE: &str = "MURMUR_EXTRA_CA_CERTIFICATES";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn certificates(input: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut list = Vec::new();
    if input.starts_with(&[0x30]) {
        list.push(input.to_vec());
    } else {
        let mut bytes = input.trim_ascii();
        while !bytes.is_empty() {
            if !bytes.starts_with(b"-----BEGIN CERTIFICATE-----") {
                return Err("Only public CA certificates are permitted".into());
            }
            let (rest, pem) = parse_x509_pem(bytes).map_err(|_| "Invalid CA certificate PEM")?;
            if !bytes[..bytes.len() - rest.len()]
                .trim_ascii_end()
                .ends_with(b"-----END CERTIFICATE-----")
            {
                return Err("Invalid CA certificate footer".into());
            }
            list.push(pem.contents);
            bytes = rest.trim_ascii_start();
        }
    }
    if list.is_empty() {
        return Err("Empty CA certificate file".into());
    }
    for der in &list {
        let (rest, cert) = parse_x509_certificate(der).map_err(|_| "Invalid CA certificate DER")?;
        if !rest.is_empty()
            || !cert.is_ca()
            || cert.key_usage()?.is_some_and(|v| !v.value.key_cert_sign())
        {
            return Err("Expected a complete public certificate with CA signing authority".into());
        }
    }
    Ok(list)
}

fn main() -> Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={VARIABLE}");
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let mut unique = Vec::new();
    if let Some(paths) = env::var_os(VARIABLE).filter(|s| !s.is_empty()) {
        for path in paths
            .to_str()
            .ok_or("Expected UTF-8 CA file names")?
            .split(';')
        {
            if path.trim().is_empty() || path.contains(['\n', '\r']) {
                return Err("Invalid CA file name".into());
            }
            let file = PathBuf::from("..").join(path.trim());
            println!("cargo:rerun-if-changed={}", file.display());
            for der in certificates(&fs::read(file)?)? {
                if !unique.contains(&der) {
                    unique.push(der);
                }
            }
        }
    }
    let mut entries = String::from("&[\n");
    for (index, der) in unique.iter().enumerate() {
        fs::write(out.join(format!("extra-{index}.der")), der)?;
        writeln!(entries, "include_bytes!(\"extra-{index}.der\"),")?;
    }
    entries.push(']');
    fs::write(out.join("extra-roots.rs"), entries)?;
    Ok(())
}
