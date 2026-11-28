//! Just enough S3 to keep one file: reading, writing and deleting an
//! object, signed with AWS Signature Version 4.
//!
//! The desktop's full client (the AWS SDK) is too heavy for a phone; this
//! one is a few hundred lines over [`ureq`], and reads connections the same
//! way: an endpoint given as `host`, `host:port` or a URL (none for AWS), a
//! region guessed from the host when left empty, and path-style addressing
//! when asked for (needed for buckets with dots in their names).

use anyhow::{Context, Result, anyhow, bail};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

/// A bucket and how to reach it.
#[derive(Clone)]
pub struct Bucket {
    agent: ureq::Agent,
    /// Normalised endpoint URL, `None` for AWS.
    endpoint: Option<String>,
    region: String,
    bucket: String,
    access_key: String,
    secret_key: String,
    path_style: bool,
}

/// The largest object read: the synchronised document is far smaller.
const MAX_OBJECT: u64 = 32 * 1024 * 1024;
pub(crate) const EMPTY_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

impl Bucket {
    pub fn new(
        agent: ureq::Agent,
        endpoint: &str,
        region: &str,
        bucket: &str,
        access_key: &str,
        secret_key: &str,
        path_style: bool,
    ) -> Self {
        let endpoint = normalize_endpoint(endpoint);
        let region = match region.trim() {
            "" => endpoint
                .as_deref()
                .and_then(guess_region)
                .unwrap_or_else(|| "us-east-1".to_owned()),
            region => region.to_owned(),
        };
        Self {
            agent,
            endpoint,
            region,
            bucket: bucket.trim().to_owned(),
            access_key: access_key.trim().to_owned(),
            secret_key: secret_key.to_owned(),
            path_style,
        }
    }

    /// The object, or None when there is none.
    pub fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let mut response = self.send("GET", key, None)?;
        match response.status().as_u16() {
            200 => Ok(Some(
                response
                    .body_mut()
                    .with_config()
                    .limit(MAX_OBJECT)
                    .read_to_vec()
                    .context("reading the object")?,
            )),
            404 => Ok(None),
            _ => Err(failure(&mut response)),
        }
    }

    pub fn put(&self, key: &str, body: &[u8]) -> Result<()> {
        let mut response = self.send("PUT", key, Some(body))?;
        match response.status().as_u16() {
            200..=299 => Ok(()),
            _ => Err(failure(&mut response)),
        }
    }

    pub fn delete(&self, key: &str) -> Result<()> {
        let mut response = self.send("DELETE", key, None)?;
        match response.status().as_u16() {
            200..=299 | 404 => Ok(()),
            _ => Err(failure(&mut response)),
        }
    }

    fn send(
        &self,
        method: &str,
        key: &str,
        body: Option<&[u8]>,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        let target = self.target(key)?;
        let payload = body.map_or_else(
            || EMPTY_SHA256.to_owned(),
            |body| hex(&Sha256::digest(body)),
        );
        let amz_date = amz_date(crate::now_ms());
        let headers = vec![
            ("host".to_owned(), target.host.clone()),
            ("x-amz-content-sha256".to_owned(), payload.clone()),
            ("x-amz-date".to_owned(), amz_date.clone()),
        ];
        let authorization = sign(
            &Signing {
                method,
                canonical_uri: &target.canonical_uri,
                query: "",
                headers: &headers,
                payload: &payload,
                amz_date: &amz_date,
                region: &self.region,
            },
            &self.access_key,
            &self.secret_key,
        );
        let request = ureq::http::Request::builder()
            .method(method)
            .uri(&target.url)
            .header("x-amz-content-sha256", &payload)
            .header("x-amz-date", &amz_date)
            .header("authorization", authorization);
        let request = match body {
            Some(body) => request
                .header("content-type", "application/octet-stream")
                .body(body.to_vec()),
            None => request.body(Vec::new()),
        }
        .context("building the request")?;
        self.agent
            .run(request)
            .map_err(|error| anyhow!("{}", crate::http::describe(&error)))
    }

    fn target(&self, key: &str) -> Result<Target> {
        if self.bucket.is_empty() {
            bail!("no bucket given");
        }
        let key = key.trim_start_matches('/');
        let encoded_key = encode_path(key);
        let (scheme, host, base) = match &self.endpoint {
            Some(endpoint) => {
                let (scheme, rest) = endpoint.split_once("://").unwrap_or(("https", endpoint));
                let (host, base) = rest
                    .split_once('/')
                    .map_or((rest, ""), |(host, base)| (host, base));
                (
                    scheme.to_owned(),
                    host.to_owned(),
                    base.trim_matches('/').to_owned(),
                )
            }
            None => (
                "https".to_owned(),
                format!("s3.{}.amazonaws.com", self.region),
                String::new(),
            ),
        };
        let base = if base.is_empty() {
            String::new()
        } else {
            format!("/{}", encode_path(&base))
        };
        let (host, canonical_uri) = if self.path_style {
            (
                host,
                format!("{base}/{}/{encoded_key}", encode_path(&self.bucket)),
            )
        } else {
            (
                format!("{}.{host}", self.bucket),
                format!("{base}/{encoded_key}"),
            )
        };
        Ok(Target {
            url: format!("{scheme}://{host}{canonical_uri}"),
            host,
            canonical_uri,
        })
    }
}

struct Target {
    url: String,
    host: String,
    canonical_uri: String,
}

/// What S3 said, in a line: its error code and message when it sent one.
pub(crate) fn failure(response: &mut ureq::http::Response<ureq::Body>) -> anyhow::Error {
    let status = response.status();
    let body = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .unwrap_or_default();
    let tag = |name: &str| {
        let open = format!("<{name}>");
        let start = body.find(&open)? + open.len();
        let end = body[start..].find(&format!("</{name}>"))? + start;
        Some(body[start..end].trim().to_owned())
    };
    match (tag("Code"), tag("Message")) {
        (Some(code), Some(message)) => anyhow!("{code}: {message} (HTTP {})", status.as_u16()),
        (Some(code), None) => anyhow!("{code} (HTTP {})", status.as_u16()),
        _ => anyhow!("HTTP {}", status.as_u16()),
    }
}

/// Accepts `host`, `host:port` or a full URL and returns a URL without a
/// trailing slash. Empty input means "AWS". The desktop does the same.
pub fn normalize_endpoint(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_end_matches('/');
    if raw.is_empty() {
        return None;
    }
    Some(if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    })
}

/// Finds a region-looking label in the endpoint host, e.g. `eu-west-2` in
/// `s3.eu-west-2.wasabisys.com`.
pub fn guess_region(endpoint: &str) -> Option<String> {
    let host = endpoint.split("://").last()?.split(['/', ':']).next()?;
    const DIRECTIONS: [&str; 5] = ["north", "south", "east", "west", "central"];
    host.split('.')
        .find(|label| {
            let parts: Vec<&str> = label.split('-').collect();
            parts.len() >= 3
                && parts[0].len() == 2
                && parts.last().is_some_and(|last| {
                    !last.is_empty() && last.chars().all(|c| c.is_ascii_digit())
                })
                && parts[1..parts.len() - 1]
                    .iter()
                    .any(|part| DIRECTIONS.iter().any(|direction| part.contains(direction)))
        })
        .map(str::to_owned)
}

/// What is signed.
pub(crate) struct Signing<'a> {
    pub(crate) method: &'a str,
    pub(crate) canonical_uri: &'a str,
    /// Already canonical (sorted, encoded).
    pub(crate) query: &'a str,
    /// Lower-case names, sorted.
    pub(crate) headers: &'a [(String, String)],
    pub(crate) payload: &'a str,
    pub(crate) amz_date: &'a str,
    pub(crate) region: &'a str,
}

/// The `Authorization` header of a request.
pub(crate) fn sign(signing: &Signing, access_key: &str, secret_key: &str) -> String {
    let mut headers: Vec<&(String, String)> = signing.headers.iter().collect();
    headers.sort_by(|a, b| a.0.cmp(&b.0));
    let canonical_headers: String = headers
        .iter()
        .map(|(name, value)| format!("{name}:{}\n", value.trim()))
        .collect();
    let signed_headers = headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_request = format!(
        "{}\n{}\n{}\n{canonical_headers}\n{signed_headers}\n{}",
        signing.method, signing.canonical_uri, signing.query, signing.payload
    );
    let date = &signing.amz_date[..8];
    let scope = format!("{date}/{}/s3/aws4_request", signing.region);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        signing.amz_date,
        hex(&Sha256::digest(canonical_request.as_bytes()))
    );
    let mut key = hmac(format!("AWS4{secret_key}").as_bytes(), date.as_bytes());
    for part in [signing.region, "s3", "aws4_request"] {
        key = hmac(&key, part.as_bytes());
    }
    let signature = hex(&hmac(&key, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
    )
}

pub(crate) fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(bytes)
}

/// Percent-encodes a path for S3: everything but the unreserved characters
/// and the slashes.
pub(crate) fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `20130524T000000Z`, in UTC.
pub(crate) fn amz_date(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

/// The date of a day counted from 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of AWS's documentation ("Example: GET Object" in
    /// "Signature Calculations for the Authorization Header").
    #[test]
    fn signs_like_the_aws_example() {
        let headers = vec![
            (
                "host".to_owned(),
                "examplebucket.s3.amazonaws.com".to_owned(),
            ),
            ("range".to_owned(), "bytes=0-9".to_owned()),
            ("x-amz-content-sha256".to_owned(), EMPTY_SHA256.to_owned()),
            ("x-amz-date".to_owned(), "20130524T000000Z".to_owned()),
        ];
        let authorization = sign(
            &Signing {
                method: "GET",
                canonical_uri: "/test.txt",
                query: "",
                headers: &headers,
                payload: EMPTY_SHA256,
                amz_date: "20130524T000000Z",
                region: "us-east-1",
            },
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        );
        assert_eq!(
            authorization,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, \
             SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, \
             Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
    }

    #[test]
    fn dates_are_in_utc() {
        assert_eq!(amz_date(0), "19700101T000000Z");
        assert_eq!(amz_date(1_369_353_600_000), "20130524T000000Z");
        assert_eq!(amz_date(1_764_288_000_000 + 3_723_000), "20251128T010203Z");
        assert_eq!(amz_date(951_782_400_000), "20000229T000000Z");
    }

    fn bucket(endpoint: &str, region: &str, name: &str, path_style: bool) -> Bucket {
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        Bucket::new(
            crate::http::agent(provider, "test"),
            endpoint,
            region,
            name,
            "a",
            "b",
            path_style,
        )
    }

    #[test]
    fn addresses_follow_the_connection() {
        let wasabi = bucket("s3.eu-west-2.wasabisys.com/", "", "cdn.example.com", true);
        assert_eq!(wasabi.region, "eu-west-2");
        let target = wasabi.target("farfile/farfile-sync.bin").unwrap();
        assert_eq!(
            target.url,
            "https://s3.eu-west-2.wasabisys.com/cdn.example.com/farfile/farfile-sync.bin"
        );
        assert_eq!(target.host, "s3.eu-west-2.wasabisys.com");

        let local = bucket("http://127.0.0.1:9000", "", "b", true);
        assert_eq!(local.region, "us-east-1");
        let target = local.target("/a b/é.bin").unwrap();
        assert_eq!(target.url, "http://127.0.0.1:9000/b/a%20b/%C3%A9.bin");
        assert_eq!(target.host, "127.0.0.1:9000");

        let aws = bucket("", "eu-west-3", "mine", false);
        assert_eq!(
            aws.target("k").unwrap().url,
            "https://mine.s3.eu-west-3.amazonaws.com/k"
        );
        let virtual_host = bucket("https://minio.example.com", "x", "mine", false);
        assert_eq!(
            virtual_host.target("k").unwrap().host,
            "mine.minio.example.com"
        );
        assert!(bucket("", "", "", false).target("k").is_err());
    }

    /// Against a real server: `S3V_TEST_S3=endpoint,access,secret,bucket`
    /// (e.g. the RustFS container of `scripts/dev-run.ps1`).
    #[test]
    #[ignore]
    fn a_live_bucket_keeps_an_object() {
        let spec = std::env::var("S3V_TEST_S3").expect("S3V_TEST_S3=endpoint,access,secret,bucket");
        let parts: Vec<&str> = spec.split(',').collect();
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let bucket = Bucket::new(
            crate::http::agent(provider, "test"),
            parts[0],
            "",
            parts[3],
            parts[1],
            parts[2],
            true,
        );
        let key = "farfile-test/a file.bin";
        bucket.put(key, b"hello").unwrap();
        assert_eq!(bucket.get(key).unwrap().as_deref(), Some(&b"hello"[..]));
        bucket.delete(key).unwrap();
        assert_eq!(bucket.get(key).unwrap(), None);
    }
}
