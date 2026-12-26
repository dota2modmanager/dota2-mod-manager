//! A Google service account key, signed into an access token.
//!
//! The exchange is one RS256 JWT and one form-encoded POST, shared by the weekly search report
//! and any other tool that talks to a Google API. The key's private half signs the assertion and
//! never appears in an error message.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use serde_json::{json, Value};

use crate::dota_watch::http::{Http, HttpError};
use crate::js::slice_utf16;

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";

enum PemKind {
    Pkcs8,
    Pkcs1,
}

/// Decode a PKCS#8 or PKCS#1 RSA private key PEM by hand, accepting literal `\n` sequences left
/// over from double-escaped JSON secrets. Never returns any part of the key in the error.
fn decode_pem_private_key(raw: &str) -> Result<(PemKind, Vec<u8>), String> {
    let normalized = raw.replace("\\n", "\n").replace('\r', "");
    let (kind, begin, end) = if normalized.contains("-----BEGIN PRIVATE KEY-----") {
        (
            PemKind::Pkcs8,
            "-----BEGIN PRIVATE KEY-----",
            "-----END PRIVATE KEY-----",
        )
    } else if normalized.contains("-----BEGIN RSA PRIVATE KEY-----") {
        (
            PemKind::Pkcs1,
            "-----BEGIN RSA PRIVATE KEY-----",
            "-----END RSA PRIVATE KEY-----",
        )
    } else {
        return Err("private_key is not a PEM private key".into());
    };
    let start = normalized
        .find(begin)
        .ok_or("private_key is not a PEM private key")?
        + begin.len();
    let tail = &normalized[start..];
    let stop = tail.find(end).ok_or("private_key has no PEM end marker")?;
    let b64: String = tail[..stop]
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let der = STANDARD
        .decode(&b64)
        .map_err(|_| "private_key is not valid base64".to_string())?;
    Ok((kind, der))
}

fn sign_rs256(private_key_pem: &str, message: &[u8]) -> Result<Vec<u8>, String> {
    let (kind, der) = decode_pem_private_key(private_key_pem)?;
    let key_pair = match kind {
        PemKind::Pkcs8 => RsaKeyPair::from_pkcs8(&der),
        PemKind::Pkcs1 => RsaKeyPair::from_der(&der),
    }
    .map_err(|_| "private_key could not be loaded as an RSA key".to_string())?;

    let rng = SystemRandom::new();
    let mut sig = vec![0u8; key_pair.public().modulus_len()];
    key_pair
        .sign(&RSA_PKCS1_SHA256, &rng, message, &mut sig)
        .map_err(|_| "RS256 signing failed".to_string())?;
    Ok(sig)
}

fn b64url_json(val: &Value) -> Result<String, String> {
    let bytes = serde_json::to_vec(val).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Build the signed RS256 JWT assertion for a service-account JSON and scope at `iat` (Unix secs).
pub fn build_jwt(key_json: &str, scope: &str, iat: u64) -> Result<String, String> {
    let key: Value = serde_json::from_str(key_json)
        .map_err(|_| "GOOGLE_SERVICE_ACCOUNT_JSON is not JSON".to_string())?;
    let email = key
        .get("client_email")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let private_key = key
        .get("private_key")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let (Some(email), Some(private_key)) = (email, private_key) else {
        return Err("that JSON has no client_email or private_key".into());
    };

    let header = b64url_json(&json!({ "alg": "RS256", "typ": "JWT" }))?;
    let claims = b64url_json(&json!({
        "iss": email,
        "scope": scope,
        "aud": TOKEN_URL,
        "iat": iat,
        "exp": iat.saturating_add(3600),
    }))?;
    let unsigned = format!("{header}.{claims}");
    let sig = sign_rs256(private_key, unsigned.as_bytes())?;
    Ok(format!("{unsigned}.{}", URL_SAFE_NO_PAD.encode(sig)))
}

fn json_error_text(val: Option<&Value>) -> String {
    match val {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Exchange a service account key for a short-lived Google OAuth2 access token at a given Unix
/// timestamp (seconds), preserving `HttpError::Unreachable` when Google never answered.
pub fn google_access_token_classified_at(
    http: &dyn Http,
    key_json: &str,
    scope: &str,
    iat: u64,
) -> Result<String, HttpError> {
    let assertion = build_jwt(key_json, scope, iat).map_err(HttpError::Other)?;
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", GRANT_TYPE)
        .append_pair("assertion", &assertion)
        .finish();

    let res = http.request_classified(
        "token",
        "POST",
        TOKEN_URL,
        &[("Content-Type", "application/x-www-form-urlencoded")],
        Some(body.as_bytes()),
    )?;
    let json = res.json().unwrap_or_else(|_| json!({}));
    if let Some(token) = json
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Ok(token.to_string());
    }
    let detail = json_error_text(json.get("error_description"));
    let detail = if detail.is_empty() {
        json_error_text(json.get("error"))
    } else {
        detail
    };
    Err(HttpError::Other(format!(
        "token: HTTP {} {}",
        res.status,
        slice_utf16(&detail, 160)
    )))
}

/// Exchange a service account key for a short-lived Google OAuth2 access token at a given Unix
/// timestamp (seconds).
pub fn google_access_token_at(
    http: &dyn Http,
    key_json: &str,
    scope: &str,
    iat: u64,
) -> Result<String, String> {
    google_access_token_classified_at(http, key_json, scope, iat).map_err(HttpError::into_message)
}

/// Exchange a service account key for a Google OAuth2 access token using the system clock.
/// Kept public for other tools (such as credential checks) that share this token exchange.
#[allow(dead_code)]
pub fn google_access_token(http: &dyn Http, key_json: &str, scope: &str) -> Result<String, String> {
    let iat = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    google_access_token_at(http, key_json, scope, iat)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::dota_watch::http::Response;

    // Throwaway 2048-bit RSA test key generated solely for these unit tests; it opens nothing.
    pub(crate) const TEST_PKCS8_B64: &str = concat!(
        "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQDYl+WSTHGpXMJrJonKnlewiBa84pttc8W4DPNh",
        "spk4yg7CWYtS1vsLi3i3qS3vVy/ibDg+8qeMn+1MX45jRAqoxiRHA91cFqB+9OuArfUfaAv/PxEBLSU0lhftzcPb",
        "gq9coODfff0bdLzl4tQv+/SBpKabwRZGXMRelYstJpMQLRC4naJ7BQ6R+l13WSGG/NDwwYHWLtReQzK+RXqtC3IA",
        "ydQNBtlTzSNUmULYyO4jo0RtD5+yQ+pAmNzAOYZWMRN/vn86pLIbkUitFGgfLnmKCXhdilv0PqGhzgJCCvN7ZGJq",
        "ss+famXCaBucUV6EkIBTZsLW+/mYHx+LjNkhqxbnAgMBAAECggEAMGAgvL/JJSAcJk15uiEKidmjZnWgbF5Ou1Bd",
        "LaVztmzexga06QAuGwKAKFkncs0A22v7VgfhZzWzDPtMtJwWW2LB6ICS+MXu+9wdG2T/GhAlmdFOrXoVVLzvRERQ",
        "ad8y5pfiEdi0ZuT4acnzRXJbRndtZN1H6dg/Xba92oxCjXpx9aoeELnegvbhGA5DYOrFDc1o+HniOkfcSNO1KAtb",
        "+Gbv9T53uoYgKXdxmAFjFkQ84n5Efz56YQsoDpwhPts9kI91tERQ1MMsc5csNN1XdypNcDQrji7c468R2M4XZIj5",
        "dxrFoQuA5Uk+XyrEB9zeadAHImyNRQi+oioeXNhYyQKBgQD2aRDKG++3plCxaYbiLrQLUHzyIBqawD9ToT4HEG/+",
        "7wvxNv6i+g/DiM3bnJaOPbX2AzUW32q7KCgattMhMxNoq7Sgek7DvEbPM5Ta3osgATP4dWKXQboOAiup3lNEnxA6",
        "jX9TeJod7pXy3KCjv5y+HXWF+QNo0lE4n9T3aSQTzwKBgQDhBcUl54KOZA+rNzQZ8xRmlDxc46ZltHhJwFO7SY8T",
        "Vj/BaSmOYhopGveE3ydl/841J6UoP1OLvqrJKLGgv/FivaJhk4TYNAE3e5YHcyM+T++/0kzv9+83b7/FQQdMvA30",
        "HJz+dYNjyay4c46Rx+agyRKDGuRKwK3/ooDpjERZaQKBgQDVzgpMY/sXLc88cSUhYobEfn07ldGfzwnjpbftZzzW",
        "RlLlZOODRFijQDPmxzL3juIw6U2KYCb65/gMXfBKEUhY/QvIZveq7NW/+bDCTHEJPyH6BtiaB+TJPOboCMnVc/Mf",
        "6yC8q5uGNzuStA8Kpjr51xPfQFbOABeLe1vNpUQxjwKBgAL6E5CbznNZyYdHVK4fNB7jSSUlcdcYmxrGq5TntTfZ",
        "RUCmxoD2tUfj7nBYj2nfB3hWjO3KYK2RmSrOGgN5ZpUa0yIdVH2TuoxkWyjAEjBJ2G8eNhxamFSQauYOJS2Ts0+O",
        "bVlEbreMPHe4N6OgFGH+JvuLCIggomymVrRAQcs5AoGAHR/RLG8ON5SkfMMX6ryHNqFsLJdmc2e71m/5cDCouUKB",
        "YCVr02R2KWi0D4vYy/BlWJOuQewNbuGNfRTeeNpKiqrsOZ2AKojIVfsiosx5LR7Y15/K7cmuka2o8rik9eU70e7W",
        "Qhl+v/PIXqo11vplTlh2RHYb2Z525rKezRYrJ0I=",
    );

    const TEST_PKCS1_B64: &str = concat!(
        "MIIEowIBAAKCAQEA2JflkkxxqVzCayaJyp5XsIgWvOKbbXPFuAzzYbKZOMoOwlmLUtb7C4t4t6kt71cv4mw4PvKn",
        "jJ/tTF+OY0QKqMYkRwPdXBagfvTrgK31H2gL/z8RAS0lNJYX7c3D24KvXKDg3339G3S85eLUL/v0gaSmm8EWRlzE",
        "XpWLLSaTEC0QuJ2iewUOkfpdd1khhvzQ8MGB1i7UXkMyvkV6rQtyAMnUDQbZU80jVJlC2MjuI6NEbQ+fskPqQJjc",
        "wDmGVjETf75/OqSyG5FIrRRoHy55igl4XYpb9D6hoc4CQgrze2RiarLPn2plwmgbnFFehJCAU2bC1vv5mB8fi4zZ",
        "IasW5wIDAQABAoIBADBgILy/ySUgHCZNebohConZo2Z1oGxeTrtQXS2lc7Zs3sYGtOkALhsCgChZJ3LNANtr+1YH",
        "4Wc1swz7TLScFltiweiAkvjF7vvcHRtk/xoQJZnRTq16FVS870REUGnfMuaX4hHYtGbk+GnJ80VyW0Z3bWTdR+nY",
        "P122vdqMQo16cfWqHhC53oL24RgOQ2DqxQ3NaPh54jpH3EjTtSgLW/hm7/U+d7qGICl3cZgBYxZEPOJ+RH8+emEL",
        "KA6cIT7bPZCPdbREUNTDLHOXLDTdV3cqTXA0K44u3OOvEdjOF2SI+XcaxaELgOVJPl8qxAfc3mnQByJsjUUIvqIq",
        "HlzYWMkCgYEA9mkQyhvvt6ZQsWmG4i60C1B88iAamsA/U6E+BxBv/u8L8Tb+ovoPw4jN25yWjj219gM1Ft9quygo",
        "GrbTITMTaKu0oHpOw7xGzzOU2t6LIAEz+HVil0G6DgIrqd5TRJ8QOo1/U3iaHe6V8tygo7+cvh11hfkDaNJROJ/U",
        "92kkE88CgYEA4QXFJeeCjmQPqzc0GfMUZpQ8XOOmZbR4ScBTu0mPE1Y/wWkpjmIaKRr3hN8nZf/ONSelKD9Ti76q",
        "ySixoL/xYr2iYZOE2DQBN3uWB3MjPk/vv9JM7/fvN2+/xUEHTLwN9Byc/nWDY8msuHOOkcfmoMkSgxrkSsCt/6KA",
        "6YxEWWkCgYEA1c4KTGP7Fy3PPHElIWKGxH59O5XRn88J46W37Wc81kZS5WTjg0RYo0Az5scy947iMOlNimAm+uf4",
        "DF3wShFIWP0LyGb3quzVv/mwwkxxCT8h+gbYmgfkyTzm6AjJ1XPzH+sgvKubhjc7krQPCqY6+dcT30BWzgAXi3tb",
        "zaVEMY8CgYAC+hOQm85zWcmHR1SuHzQe40klJXHXGJsaxquU57U32UVApsaA9rVH4+5wWI9p3wd4VoztymCtkZkq",
        "zhoDeWaVGtMiHVR9k7qMZFsowBIwSdhvHjYcWphUkGrmDiUtk7NPjm1ZRG63jDx3uDejoBRh/ib7iwiIIKJspla0",
        "QEHLOQKBgB0f0SxvDjeUpHzDF+q8hzahbCyXZnNnu9Zv+XAwqLlCgWAla9NkdilotA+L2MvwZViTrkHsDW7hjX0U",
        "3njaSoqq7DmdgCqIyFX7IqLMeS0e2Nefyu3JrpGtqPK4pPXlO9Hu1kIZfr/zyF6qNdb6ZU5YdkR2G9meduayns0W",
        "KydC",
    );

    // Known-answer RS256 signature computed by Node 24 crypto.createSign('RSA-SHA256') for the
    // throwaway key above, scope webmasters.readonly, and iat = 1700000000.
    const EXPECTED_SIG: &str = concat!(
        "0WQTpvIL6amtPQe2KtGwj3j2W0wVCqhFzqdVW0GzXPyXOBvSQkzwO7det6ydt6a5ANIAH3e5CmEeMrpRKv1lMA6-",
        "D3ru-pNyRiOmgJzMvQUcmm373VbBmfIhHcLLKIjWr3-O69E_wXxRJZ8LDbe1HtMrSYR2Y4zFYQx4hvQSBuWRSOMj",
        "JILRw2Sd4YTgK4VfJGTvipAtCsle8EEYr8nxjjr5_0PxJdDrvqFni47fsuUOBGCfbSmzHE4ijbQlJ0i9b5YrSkEu",
        "qZER3SYLCtNhOYTrMR6Z5hUvz6vcVTIzwookchh3nHXRmSucQBe8lfiCLGR--d8R_3_iGwv025l_2w",
    );

    pub(crate) fn test_service_account_json() -> String {
        let pem = format!(
            "{}\n{}\n{}\n",
            concat!("-----BEGIN ", "PRIVATE KEY-----"),
            TEST_PKCS8_B64,
            concat!("-----END ", "PRIVATE KEY-----"),
        );
        json!({
            "client_email": "test@example.iam.gserviceaccount.com",
            "private_key": pem,
        })
        .to_string()
    }

    #[test]
    fn jwt_signature_matches_node_and_verifies_with_ring() {
        let key_json = test_service_account_json();
        let jwt = build_jwt(
            &key_json,
            "https://www.googleapis.com/auth/webmasters.readonly",
            1_700_000_000,
        )
        .unwrap();
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[2], EXPECTED_SIG);

        // Also verify cryptographically with ring's public key verifier.
        let der = STANDARD.decode(TEST_PKCS8_B64).unwrap();
        let pair = RsaKeyPair::from_pkcs8(&der).unwrap();
        let pub_key = ring::signature::UnparsedPublicKey::new(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            pair.public().as_ref(),
        );
        let signing_input = format!("{}.{}", parts[0], parts[1]);
        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        pub_key
            .verify(signing_input.as_bytes(), &sig_bytes)
            .unwrap();
    }

    #[test]
    fn accepts_literal_backslash_n_and_pkcs1_pem() {
        let escaped_pem = format!(
            "{}\\n{}\\n{}",
            concat!("-----BEGIN ", "PRIVATE KEY-----"),
            TEST_PKCS8_B64,
            concat!("-----END ", "PRIVATE KEY-----"),
        );
        let key_json = json!({
            "client_email": "test@example.iam.gserviceaccount.com",
            "private_key": escaped_pem,
        })
        .to_string();
        let jwt = build_jwt(
            &key_json,
            "https://www.googleapis.com/auth/webmasters.readonly",
            1_700_000_000,
        )
        .unwrap();
        assert_eq!(jwt.split('.').nth(2).unwrap(), EXPECTED_SIG);

        let pkcs1_pem = format!(
            "{}\n{}\n{}\n",
            concat!("-----BEGIN RSA ", "PRIVATE KEY-----"),
            TEST_PKCS1_B64,
            concat!("-----END RSA ", "PRIVATE KEY-----"),
        );
        let key_json_pkcs1 = json!({
            "client_email": "test@example.iam.gserviceaccount.com",
            "private_key": pkcs1_pem,
        })
        .to_string();
        let jwt_pkcs1 = build_jwt(
            &key_json_pkcs1,
            "https://www.googleapis.com/auth/webmasters.readonly",
            1_700_000_000,
        )
        .unwrap();
        assert_eq!(jwt_pkcs1.split('.').nth(2).unwrap(), EXPECTED_SIG);
    }

    #[test]
    fn invalid_inputs_and_errors_never_leak_key() {
        assert_eq!(
            build_jwt("{not json", "scope", 1).unwrap_err(),
            "GOOGLE_SERVICE_ACCOUNT_JSON is not JSON"
        );
        assert_eq!(
            build_jwt(r#"{"client_email":"a@b"}"#, "scope", 1).unwrap_err(),
            "that JSON has no client_email or private_key"
        );
        let secret_marker = "SUPER_SECRET_KEY_MATERIAL_DO_NOT_LEAK";
        let bad = json!({ "client_email": "a@b", "private_key": secret_marker }).to_string();
        let err = build_jwt(&bad, "scope", 1).unwrap_err();
        assert!(!err.contains(secret_marker));
    }

    struct StubHttp {
        res: Response,
        seen_body: RefCell<String>,
    }

    impl Http for StubHttp {
        fn request(
            &self,
            _what: &str,
            method: &str,
            url: &str,
            headers: &[(&str, &str)],
            body: Option<&[u8]>,
        ) -> Result<Response, String> {
            assert_eq!(method, "POST");
            assert_eq!(url, TOKEN_URL);
            assert!(headers.contains(&("Content-Type", "application/x-www-form-urlencoded")));
            *self.seen_body.borrow_mut() =
                String::from_utf8_lossy(body.unwrap_or_default()).into_owned();
            Ok(self.res.clone())
        }
    }

    #[test]
    fn token_exchange_returns_token_and_formats_errors() {
        let http = StubHttp {
            res: Response {
                status: 200,
                body: br#"{"access_token":"ya29.test"}"#.to_vec(),
            },
            seen_body: RefCell::new(String::new()),
        };
        let tok = google_access_token_at(
            &http,
            &test_service_account_json(),
            "https://www.googleapis.com/auth/webmasters.readonly",
            1_700_000_000,
        )
        .unwrap();
        assert_eq!(tok, "ya29.test");
        let sent = http.seen_body.borrow();
        assert!(sent.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer"));
        assert!(sent.contains(EXPECTED_SIG));

        let err_http = StubHttp {
            res: Response {
                status: 400,
                body: br#"{"error":"invalid_grant","error_description":"Invalid JWT Signature."}"#
                    .to_vec(),
            },
            seen_body: RefCell::new(String::new()),
        };
        let err = google_access_token_at(
            &err_http,
            &test_service_account_json(),
            "scope",
            1_700_000_000,
        )
        .unwrap_err();
        assert_eq!(err, "token: HTTP 400 Invalid JWT Signature.");
    }
}
