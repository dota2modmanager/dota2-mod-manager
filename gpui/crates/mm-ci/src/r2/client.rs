//! Talking to Cloudflare R2 over S3 with AWS Signature Version 4.
//!
//! Credentials come from `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY` and
//! `R2_BUCKET` (default `d2mm-mods`). No secret ever appears in an error message.

use indexmap::IndexMap;
use ring::hmac;
use sha2::{Digest, Sha256};

use crate::dota_watch::http::{Http, HttpError};
use crate::js::{format_amz_stamp, slice_utf16};

pub const DEFAULT_BUCKET: &str = "d2mm-mods";

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    crate::hex(&digest)
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&k, data).as_ref().to_vec()
}

/// RFC 3986 percent-encoding for a single S3 path segment.
///
/// Unlike JS `encodeURIComponent`, S3 percent-encodes `! ' ( ) *`. One mod in the catalog is called
/// `Techies Bismillah Blast Off!.zip` and failed with 403 SignatureDoesNotMatch until `!` was encoded.
pub fn rfc3986(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The path as SigV4 wants it: every segment RFC 3986 encoded, `/` separators left alone.
pub fn encode_path(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 1);
    out.push('/');
    for (i, seg) in key.split('/').enumerate() {
        if i > 0 {
            out.push('/');
        }
        out.push_str(&rfc3986(seg));
    }
    out
}

#[derive(Debug, Clone)]
pub struct R2Client {
    pub account: String,
    pub key: String,
    pub secret: String,
    pub bucket: String,
    /// Override scheme + host for loopback tests (e.g. `http://127.0.0.1:12345`).
    #[cfg(test)]
    pub(crate) endpoint_override: Option<(String, String)>,
}

impl R2Client {
    pub fn new(account: String, key: String, secret: String, bucket: String) -> Self {
        Self {
            account,
            key,
            secret,
            bucket: if bucket.is_empty() {
                DEFAULT_BUCKET.into()
            } else {
                bucket
            },
            #[cfg(test)]
            endpoint_override: None,
        }
    }

    pub fn from_env() -> Self {
        Self::new(
            std::env::var("R2_ACCOUNT_ID").unwrap_or_default(),
            std::env::var("R2_ACCESS_KEY_ID").unwrap_or_default(),
            std::env::var("R2_SECRET_ACCESS_KEY").unwrap_or_default(),
            std::env::var("R2_BUCKET").unwrap_or_else(|_| DEFAULT_BUCKET.into()),
        )
    }

    pub fn configured(&self) -> bool {
        !self.account.is_empty() && !self.key.is_empty() && !self.secret.is_empty()
    }

    pub fn host(&self) -> String {
        #[cfg(test)]
        if let Some((_, ref h)) = self.endpoint_override {
            return h.clone();
        }
        format!("{}.r2.cloudflarestorage.com", self.account)
    }

    fn scheme(&self) -> &str {
        #[cfg(test)]
        if let Some((ref s, _)) = self.endpoint_override {
            return s;
        }
        "https"
    }

    pub fn url(&self, object_path: &str, query: &str) -> String {
        let base = format!(
            "{}://{}{}",
            self.scheme(),
            self.host(),
            encode_path(object_path)
        );
        if query.is_empty() {
            base
        } else {
            format!("{base}?{query}")
        }
    }

    /// SigV4 signing for R2 (`region = "auto"`, `service = "s3"`). The clock is an argument so
    /// tests can hold the signature to a fixed timestamp.
    pub fn sign(
        &self,
        method: &str,
        object_path: &str,
        payload_hash: &str,
        extra_headers: &[(&str, &str)],
        query: &str,
        now_ms: i64,
    ) -> IndexMap<String, String> {
        let stamp = format_amz_stamp(now_ms);
        let date = &stamp[..8];
        let host = self.host();

        let mut all: IndexMap<String, String> = IndexMap::new();
        all.insert("host".into(), host);
        all.insert("x-amz-content-sha256".into(), payload_hash.into());
        all.insert("x-amz-date".into(), stamp.clone());
        for (k, v) in extra_headers {
            let lower = k.to_ascii_lowercase();
            // Match JS object spread: an extra header overrides a default of the same lowercase name.
            if let Some(existing) = all
                .keys()
                .find(|ek| ek.eq_ignore_ascii_case(&lower))
                .cloned()
            {
                all.shift_remove(&existing);
            }
            all.insert((*k).to_string(), (*v).to_string());
        }

        let mut names: Vec<String> = all.keys().map(|k| k.to_ascii_lowercase()).collect();
        names.sort();

        let mut canonical_headers = String::new();
        for name in &names {
            let val = all
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.trim())
                .unwrap_or("");
            canonical_headers.push_str(name);
            canonical_headers.push(':');
            canonical_headers.push_str(val);
            canonical_headers.push('\n');
        }
        let signed_headers = names.join(";");
        let canonical = format!(
            "{method}\n{}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}",
            encode_path(object_path)
        );
        let scope = format!("{date}/auto/s3/aws4_request");
        let to_sign = format!(
            "AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{}",
            sha256_hex(canonical.as_bytes())
        );

        let k_date = hmac_sha256(format!("AWS4{}", self.secret).as_bytes(), date.as_bytes());
        let k_region = hmac_sha256(&k_date, b"auto");
        let k_service = hmac_sha256(&k_region, b"s3");
        let k_signing = hmac_sha256(&k_service, b"aws4_request");
        let signature = crate::hex(&hmac_sha256(&k_signing, to_sign.as_bytes()));

        all.insert(
            "Authorization".into(),
            format!(
                "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
                self.key
            ),
        );
        all
    }

    /// List every object under `prefix` as an ordered map of key to byte size.
    pub fn list(
        &self,
        http: &dyn Http,
        prefix: &str,
        now_ms: &dyn Fn() -> i64,
    ) -> Result<IndexMap<String, u64>, HttpError> {
        let mut have = IndexMap::new();
        let mut token = String::new();
        let empty_hash = sha256_hex(b"");

        loop {
            let mut params: Vec<(&str, &str)> = vec![("list-type", "2"), ("max-keys", "1000")];
            if !prefix.is_empty() {
                params.push(("prefix", prefix));
            }
            if !token.is_empty() {
                params.push(("continuation-token", &token));
            }
            params.sort_by_key(|(k, _)| *k);
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in params {
                ser.append_pair(k, v);
            }
            let query = ser.finish();

            let signed = self.sign("GET", &self.bucket, &empty_hash, &[], &query, now_ms());
            let hdrs: Vec<(&str, &str)> = signed
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let req_url = self.url(&self.bucket, &query);
            let res = http.request_classified("r2 list", "GET", &req_url, &hdrs, None)?;
            let xml = String::from_utf8_lossy(&res.body);
            if !res.ok() {
                return Err(HttpError::Other(format!(
                    "list: HTTP {} {}",
                    res.status,
                    slice_utf16(&xml, 300)
                )));
            }
            parse_list_xml(&xml, &mut have);
            token = next_continuation_token(&xml).unwrap_or_default();
            if token.is_empty() {
                break;
            }
        }
        Ok(have)
    }

    /// Write one object.
    pub fn put(
        &self,
        http: &dyn Http,
        object_key: &str,
        body: &[u8],
        content_type: &str,
        cache_control: Option<&str>,
        now_ms: i64,
    ) -> Result<(), String> {
        let full = format!("{}/{object_key}", self.bucket);
        let payload_hash = sha256_hex(body);
        let len_str = body.len().to_string();
        let mut extra: Vec<(&str, &str)> =
            vec![("content-length", &len_str), ("content-type", content_type)];
        if let Some(cc) = cache_control.filter(|s| !s.is_empty()) {
            extra.push(("cache-control", cc));
        }
        let signed = self.sign("PUT", &full, &payload_hash, &extra, "", now_ms);
        let hdrs: Vec<(&str, &str)> = signed
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let req_url = self.url(&full, "");
        let res = http.request("r2 put", "PUT", &req_url, &hdrs, Some(body))?;
        if !res.ok() {
            let text = String::from_utf8_lossy(&res.body);
            return Err(format!(
                "put {object_key}: HTTP {} {}",
                res.status,
                slice_utf16(&text, 200)
            ));
        }
        Ok(())
    }

    /// Remove one object. A 404 is not an error.
    pub fn remove(&self, http: &dyn Http, object_key: &str, now_ms: i64) -> Result<(), String> {
        let full = format!("{}/{object_key}", self.bucket);
        let empty_hash = sha256_hex(b"");
        let signed = self.sign("DELETE", &full, &empty_hash, &[], "", now_ms);
        let hdrs: Vec<(&str, &str)> = signed
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let req_url = self.url(&full, "");
        let res = http.request("r2 delete", "DELETE", &req_url, &hdrs, None)?;
        if !res.ok() && res.status != 404 {
            let text = String::from_utf8_lossy(&res.body);
            return Err(format!(
                "delete {object_key}: HTTP {} {}",
                res.status,
                slice_utf16(&text, 200)
            ));
        }
        Ok(())
    }
}

fn unescape_xml(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Extract `<Key>...</Key> ... <Size>...</Size>` pairs from an S3 ListObjectsV2 XML reply.
pub fn parse_list_xml(xml: &str, out: &mut IndexMap<String, u64>) {
    let mut rest = xml;
    while let Some(k_start) = rest.find("<Key>") {
        let after_k = &rest[k_start + 5..];
        let Some(k_end) = after_k.find("</Key>") else {
            break;
        };
        let key_raw = &after_k[..k_end];
        rest = &after_k[k_end + 6..];
        if key_raw.contains('<') {
            continue;
        }
        let Some(s_start) = rest.find("<Size>") else {
            break;
        };
        let after_s = &rest[s_start + 6..];
        let Some(s_end) = after_s.find("</Size>") else {
            break;
        };
        let size_raw = &after_s[..s_end];
        rest = &after_s[s_end + 7..];
        if let Ok(size) = size_raw.parse::<u64>() {
            out.insert(unescape_xml(key_raw), size);
        }
    }
}

pub fn next_continuation_token(xml: &str) -> Option<String> {
    let start = xml.find("<NextContinuationToken>")? + 23;
    let tail = &xml[start..];
    let end = tail.find('<')?;
    let tok = &tail[..end];
    if tok.is_empty() {
        None
    } else {
        Some(unescape_xml(tok))
    }
}
