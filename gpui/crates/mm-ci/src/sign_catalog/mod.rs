//! Sign catalog files with an Ed25519 key pair (`mm-ci sign-catalog --keygen | <file>...`).
//!
//! Replaces `tools/sign-catalog.js`. Private keys are PKCS#8 v1 PEM, public keys are base64 SPKI
//! DER, and signatures are base64 raw Ed25519 signatures — byte-for-byte compatible with the old
//! Node script and with `mm_core::catalog_signature::verify`.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

use ed25519_dalek::{Signer, SigningKey};

use crate::bases::base64_of;
use crate::rollback::sign::parse_private_key;
use crate::Out;

/// RFC 8410 PKCS#8 v1 DER prefix for an Ed25519 private key (32-byte seed follows).
const PKCS8_V1_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

/// RFC 8410 SubjectPublicKeyInfo DER prefix for an Ed25519 public key (32-byte key follows).
const SPKI_PREFIX: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];

/// Encode a 32-byte Ed25519 seed as PKCS#8 v1 PEM, matching Node's
/// `privateKey.export({ type: 'pkcs8', format: 'pem' })`.
pub fn encode_private_pem(signing_key: &SigningKey) -> String {
    let mut der = Vec::with_capacity(PKCS8_V1_PREFIX.len() + 32);
    der.extend_from_slice(&PKCS8_V1_PREFIX);
    der.extend_from_slice(&signing_key.to_bytes());
    let b64 = base64_of(&der);
    format!("-----BEGIN PRIVATE KEY-----\n{b64}\n-----END PRIVATE KEY-----\n")
}

/// Encode an Ed25519 verifying key as base64 SPKI DER, matching Node's
/// `publicKey.export({ type: 'spki', format: 'der' }).toString('base64')`.
pub fn encode_public_spki_b64(signing_key: &SigningKey) -> String {
    let mut der = Vec::with_capacity(SPKI_PREFIX.len() + 32);
    der.extend_from_slice(&SPKI_PREFIX);
    der.extend_from_slice(signing_key.verifying_key().as_bytes());
    base64_of(&der)
}

/// Atomically create a new private key file (`O_CREAT | O_EXCL`, mode 0600 on Unix) so an
/// existing key is never overwritten across a check-then-write gap.
fn write_new_secret_file(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(content)
}

pub fn keygen_with_seed(key_file: &str, seed: [u8; 32], out: Out) -> Result<u8, String> {
    let signing_key = SigningKey::from_bytes(&seed);
    let pem = encode_private_pem(&signing_key);
    match write_new_secret_file(Path::new(key_file), pem.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            return Err(format!(
                "{key_file} already exists. Delete it first if you really mean to replace the key."
            ));
        }
        Err(e) => return Err(format!("{key_file}: {e}")),
    }
    let spki = encode_public_spki_b64(&signing_key);
    tell!(
        out,
        "private key written to {key_file} - keep this file, it is the whole secret"
    );
    tell!(out, "\npublic key (give this line to the client authors):\n");
    tell!(out, "{spki}");
    Ok(0)
}

pub fn sign_files(key_file: &str, files: &[String], out: Out) -> Result<u8, String> {
    let key_path = Path::new(key_file);
    if !key_path.exists() {
        return Err(format!(
            "no {key_file} here. Run --keygen first, or point CATALOG_KEY at the key."
        ));
    }
    let pem = fs::read_to_string(key_path).map_err(|e| format!("{key_file}: {e}"))?;
    let signer = parse_private_key(&pem)?;
    for file in files {
        let data = fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        let sig = base64_of(&signer.sign(&data).to_bytes());
        let sig_path = format!("{file}.sig");
        fs::write(&sig_path, format!("{sig}\n")).map_err(|e| format!("{sig_path}: {e}"))?;
        let base = Path::new(file)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| file.clone());
        tell!(out, "{base} -> {base}.sig");
    }
    tell!(
        out,
        "\n{} file(s) signed. Commit the .sig files next to the data.",
        files.len()
    );
    Ok(0)
}

pub fn run_with_key(args: &[String], key_file: &str, out: Out) -> Result<u8, String> {
    if args.first().is_some_and(|a| a == "--keygen") {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).map_err(|e| format!("random seed failed: {e}"))?;
        keygen_with_seed(key_file, seed, out)
    } else if !args.is_empty() {
        sign_files(key_file, args, out)
    } else {
        tell!(out, "usage: mm-ci sign-catalog --keygen");
        tell!(out, "       mm-ci sign-catalog <file> [file...]");
        Ok(0)
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let key_file = std::env::var("CATALOG_KEY")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "catalog-key.pem".into());
    run_with_key(args, &key_file, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::catalog_signature;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let mut seed = [0u8; 8];
        let _ = getrandom::fill(&mut seed);
        let hex: String = seed.iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("mm-ci-sign-catalog-{tag}-{hex}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keygen_and_sign_round_trip_and_refuse_overwrite() {
        let dir = temp_dir("rt");
        let key_path = dir.join("catalog-key.pem");
        let key_str = key_path.to_string_lossy().into_owned();

        let mut out = Vec::new();
        let seed = [0x42u8; 32];
        assert_eq!(keygen_with_seed(&key_str, seed, &mut out).unwrap(), 0);
        let printed = String::from_utf8(out).unwrap();
        let pub_b64 = printed.lines().last().unwrap().trim().to_string();
        assert_eq!(pub_b64.len(), 60);

        // Second keygen must refuse without overwriting the existing key
        let pem_before = fs::read_to_string(&key_path).unwrap();
        let mut out2 = Vec::new();
        let err = keygen_with_seed(&key_str, [0x99u8; 32], &mut out2).unwrap_err();
        assert!(err.contains("already exists"));
        assert_eq!(fs::read_to_string(&key_path).unwrap(), pem_before);

        // Sign a file and verify via mm-core's catalog_signature::verify
        let data_path = dir.join("mods.json");
        let payload = b"{\"mods\":[{\"name\":\"test\"}]}\n";
        fs::write(&data_path, payload).unwrap();

        let mut out3 = Vec::new();
        let args = vec![data_path.to_string_lossy().into_owned()];
        assert_eq!(run_with_key(&args, &key_str, &mut out3).unwrap(), 0);
        let sign_out = String::from_utf8(out3).unwrap();
        assert!(sign_out.contains("mods.json -> mods.json.sig"));
        assert!(sign_out.contains("1 file(s) signed."));

        let sig_text = fs::read_to_string(dir.join("mods.json.sig")).unwrap();
        assert!(sig_text.ends_with('\n'));
        assert!(catalog_signature::verify(payload, &sig_text, &pub_b64));
        assert!(!catalog_signature::verify(b"tampered", &sig_text, &pub_b64));

        // PEM also parses cleanly with bases::private_key
        assert!(crate::bases::private_key(&pem_before).is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_key_and_usage() {
        let dir = temp_dir("miss");
        let key_str = dir.join("nope.pem").to_string_lossy().into_owned();
        let mut out = Vec::new();
        let err = run_with_key(&["foo.json".into()], &key_str, &mut out).unwrap_err();
        assert!(err.contains("Run --keygen first"));

        let mut usage = Vec::new();
        assert_eq!(run_with_key(&[], &key_str, &mut usage).unwrap(), 0);
        assert!(String::from_utf8(usage).unwrap().contains("usage:"));
        let _ = fs::remove_dir_all(&dir);
    }
}
