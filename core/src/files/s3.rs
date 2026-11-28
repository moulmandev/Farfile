//! S3 as a tree of folders: the buckets at the root, then the prefixes
//! ending at a `/` as folders and the objects as files. Signed with AWS
//! Signature Version 4 by the helpers of [`crate::s3`], over [`ureq`].
//!
//! A bucket in another region than the connection's answers with its
//! region (`x-amz-bucket-region`): the request is made again there, and the
//! bucket's region remembered.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use sha2::{Digest, Sha256};

use super::{Entry, Error, Kind, Progress, Remote};
use crate::s3::{
    EMPTY_SHA256, Signing, amz_date, encode_path, failure, guess_region, hex, hmac,
    normalize_endpoint, sign,
};

/// Larger files go up in parts of this size.
const PART: u64 = 16 * 1024 * 1024;
/// Pages of a listing read at most (1000 entries each).
const MAX_PAGES: usize = 50;
/// The longest a shared link may last (S3's own limit).
pub const MAX_LINK: u64 = 7 * 24 * 3600;

pub struct S3Remote {
    agent: ureq::Agent,
    /// Normalised endpoint URL, `None` for AWS.
    endpoint: Option<String>,
    region: String,
    access_key: String,
    secret_key: String,
    path_style: bool,
    /// The region of each bucket that answered from another.
    regions: HashMap<String, String>,
}

/// A request's body.
enum Body<'a> {
    Empty,
    Bytes(&'a [u8]),
}

/// Where a request goes.
struct Address {
    url: String,
    host: String,
    canonical_uri: String,
}

impl S3Remote {
    pub fn new(
        agent: ureq::Agent,
        endpoint: &str,
        region: &str,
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
            access_key: access_key.trim().to_owned(),
            secret_key: secret_key.to_owned(),
            path_style,
            regions: HashMap::new(),
        }
    }

    fn region_of(&self, bucket: Option<&str>) -> &str {
        bucket
            .and_then(|bucket| self.regions.get(bucket))
            .map_or(self.region.as_str(), String::as_str)
    }

    fn address(&self, bucket: Option<&str>, key: &str) -> Address {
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
                format!("s3.{}.amazonaws.com", self.region_of(bucket)),
                String::new(),
            ),
        };
        let base = if base.is_empty() {
            String::new()
        } else {
            format!("/{}", encode_path(&base))
        };
        let key = encode_path(key.trim_start_matches('/'));
        let (host, canonical_uri) = match bucket {
            None => (host, format!("{base}/")),
            // A bucket with dots in its name breaks the certificate of a
            // virtual host: in the path, like asked.
            Some(bucket) if self.path_style || bucket.contains('.') => {
                (host, format!("{base}/{}/{key}", encode_path(bucket)))
            }
            Some(bucket) => (format!("{bucket}.{host}"), format!("{base}/{key}")),
        };
        Address {
            url: format!("{scheme}://{host}{canonical_uri}"),
            host,
            canonical_uri,
        }
    }

    /// Sends a signed request; once more in the bucket's own region when it
    /// says it lives elsewhere.
    fn request(
        &mut self,
        method: &str,
        bucket: Option<&str>,
        key: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Body<'_>,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        for attempt in 0..2 {
            let response = self.send(method, bucket, key, query, headers, &body)?;
            let moved = response
                .headers()
                .get("x-amz-bucket-region")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let status = response.status().as_u16();
            if attempt == 0
                && matches!(status, 301 | 307 | 400)
                && let (Some(bucket), Some(region)) = (bucket, moved)
                && region != self.region_of(Some(bucket))
            {
                self.regions.insert(bucket.to_owned(), region);
                continue;
            }
            return Ok(response);
        }
        unreachable!("the loop returns on its second turn")
    }

    fn send(
        &self,
        method: &str,
        bucket: Option<&str>,
        key: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: &Body<'_>,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        let address = self.address(bucket, key);
        let bytes: &[u8] = match body {
            Body::Empty => &[],
            Body::Bytes(bytes) => bytes,
        };
        let payload = match body {
            Body::Empty => EMPTY_SHA256.to_owned(),
            Body::Bytes(bytes) => hex(&Sha256::digest(bytes)),
        };
        let amz_date = amz_date(crate::now_ms());
        let query = canonical_query(query);
        let mut signed = vec![
            ("host".to_owned(), address.host.clone()),
            ("x-amz-content-sha256".to_owned(), payload.clone()),
            ("x-amz-date".to_owned(), amz_date.clone()),
        ];
        for (name, value) in headers {
            if name.starts_with("x-amz-") {
                signed.push(((*name).to_owned(), value.clone()));
            }
        }
        let authorization = sign(
            &Signing {
                method,
                canonical_uri: &address.canonical_uri,
                query: &query,
                headers: &signed,
                payload: &payload,
                amz_date: &amz_date,
                region: self.region_of(bucket),
            },
            &self.access_key,
            &self.secret_key,
        );
        let url = if query.is_empty() {
            address.url
        } else {
            format!("{}?{query}", address.url)
        };
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(&url)
            .header("x-amz-content-sha256", &payload)
            .header("x-amz-date", &amz_date)
            .header("authorization", authorization);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        let request = request
            .body(bytes.to_vec())
            .context("building the request")?;
        self.agent
            .run(request)
            .map_err(|error| anyhow!("{}", crate::http::describe(&error)))
    }

    /// Fails with S3's own words unless the answer is a success.
    fn expect_ok(response: &mut ureq::http::Response<ureq::Body>, path: &str) -> Result<()> {
        match response.status().as_u16() {
            200..=299 => Ok(()),
            404 => Err(Error::NotFound(path.to_owned()).into()),
            403 => {
                let said = failure(response);
                Err(anyhow::Error::new(Error::Denied(path.to_owned())).context(said.to_string()))
            }
            _ => Err(failure(response)),
        }
    }

    fn read_text(response: &mut ureq::http::Response<ureq::Body>) -> Result<String> {
        response
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_string()
            .context("reading the answer")
    }

    fn buckets(&mut self) -> Result<Vec<Entry>> {
        let mut response = self.request("GET", None, "", &[], &[], Body::Empty)?;
        Self::expect_ok(&mut response, "/")?;
        let text = Self::read_text(&mut response)?;
        let document = roxmltree::Document::parse(&text).context("reading the list of buckets")?;
        let mut entries: Vec<Entry> = document
            .descendants()
            .filter(|node| node.tag_name().name() == "Bucket")
            .filter_map(|node| {
                let name = child_text(node, "Name")?;
                Some(Entry {
                    path: format!("/{name}"),
                    name,
                    kind: Kind::Folder,
                    size: None,
                    modified: child_text(node, "CreationDate")
                        .and_then(|date| parse_iso8601(&date)),
                    permissions: None,
                })
            })
            .collect();
        super::sort(&mut entries);
        Ok(entries)
    }

    /// The objects and prefixes under `prefix`: one level with `delimiter`,
    /// everything without.
    fn objects(&mut self, bucket: &str, prefix: &str, delimiter: bool) -> Result<Vec<Entry>> {
        let mut entries = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut query = vec![("list-type", "2".to_owned()), ("prefix", prefix.to_owned())];
            if delimiter {
                query.push(("delimiter", "/".to_owned()));
            }
            if let Some(token) = &token {
                query.push(("continuation-token", token.clone()));
            }
            let mut response = self.request("GET", Some(bucket), "", &query, &[], Body::Empty)?;
            Self::expect_ok(&mut response, &format!("/{bucket}/{prefix}"))?;
            let text = Self::read_text(&mut response)?;
            let document = roxmltree::Document::parse(&text).context("reading the listing")?;
            for node in document
                .root_element()
                .children()
                .filter(roxmltree::Node::is_element)
            {
                match node.tag_name().name() {
                    "CommonPrefixes" => {
                        if let Some(folder) = child_text(node, "Prefix") {
                            let name = folder[prefix.len()..].trim_end_matches('/').to_owned();
                            if !name.is_empty() {
                                entries.push(Entry {
                                    name,
                                    path: format!("/{bucket}/{}", folder.trim_end_matches('/')),
                                    kind: Kind::Folder,
                                    size: None,
                                    modified: None,
                                    permissions: None,
                                });
                            }
                        }
                    }
                    "Contents" => {
                        let Some(key) = child_text(node, "Key") else {
                            continue;
                        };
                        // The marker of the folder itself.
                        if key == prefix {
                            continue;
                        }
                        let name = key[prefix.len().min(key.len())..].to_owned();
                        entries.push(Entry {
                            path: format!("/{bucket}/{key}"),
                            kind: if key.ends_with('/') {
                                Kind::Folder
                            } else {
                                Kind::File
                            },
                            name: name.trim_end_matches('/').to_owned(),
                            size: child_text(node, "Size").and_then(|size| size.parse().ok()),
                            modified: child_text(node, "LastModified")
                                .and_then(|date| parse_iso8601(&date)),
                            permissions: None,
                        });
                    }
                    _ => {}
                }
            }
            let truncated = child_text(document.root_element(), "IsTruncated")
                .is_some_and(|value| value == "true");
            token = child_text(document.root_element(), "NextContinuationToken");
            if !truncated || token.is_none() {
                break;
            }
        }
        Ok(entries)
    }

    fn head(&mut self, bucket: &str, key: &str, path: &str) -> Result<Option<Entry>> {
        let response = self.request("HEAD", Some(bucket), key, &[], &[], Body::Empty)?;
        match response.status().as_u16() {
            200..=299 => {
                let header = |name: &str| {
                    response
                        .headers()
                        .get(name)
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_owned)
                };
                Ok(Some(Entry {
                    name: super::name_of(path).to_owned(),
                    path: path.to_owned(),
                    kind: Kind::File,
                    size: header("content-length").and_then(|size| size.parse().ok()),
                    modified: header("last-modified").and_then(|date| parse_http_date(&date)),
                    permissions: None,
                }))
            }
            404 => Ok(None),
            403 => Err(Error::Denied(path.to_owned()).into()),
            status => bail!("HTTP {status}"),
        }
    }

    fn delete_key(&mut self, bucket: &str, key: &str) -> Result<()> {
        let mut response = self.request("DELETE", Some(bucket), key, &[], &[], Body::Empty)?;
        match response.status().as_u16() {
            200..=299 | 404 => Ok(()),
            _ => Err(failure(&mut response)),
        }
    }

    fn copy_key(&mut self, bucket: &str, from: &str, to_bucket: &str, to: &str) -> Result<()> {
        let source = format!("/{}/{}", encode_path(bucket), encode_path(from));
        let mut response = self.request(
            "PUT",
            Some(to_bucket),
            to,
            &[],
            &[("x-amz-copy-source", source)],
            Body::Empty,
        )?;
        Self::expect_ok(&mut response, &format!("/{bucket}/{from}"))?;
        // A copy can fail after its 200: the error is then in the body.
        let text = Self::read_text(&mut response).unwrap_or_default();
        if text.contains("<Error>") {
            bail!(
                "{}",
                text.lines()
                    .find(|line| line.contains("Message"))
                    .unwrap_or(&text)
                    .trim()
            );
        }
        Ok(())
    }

    fn put_object(&mut self, bucket: &str, key: &str, bytes: &[u8]) -> Result<()> {
        let mut response = self.request(
            "PUT",
            Some(bucket),
            key,
            &[],
            &[("content-type", content_type(key).to_owned())],
            Body::Bytes(bytes),
        )?;
        Self::expect_ok(&mut response, &format!("/{bucket}/{key}"))
    }

    fn upload_parts(
        &mut self,
        bucket: &str,
        key: &str,
        file: &mut std::fs::File,
        total: u64,
        progress: Progress<'_>,
    ) -> Result<()> {
        let mut response = self.request(
            "POST",
            Some(bucket),
            key,
            &[("uploads", String::new())],
            &[("content-type", content_type(key).to_owned())],
            Body::Empty,
        )?;
        Self::expect_ok(&mut response, key)?;
        let text = Self::read_text(&mut response)?;
        let document = roxmltree::Document::parse(&text).context("starting the upload")?;
        let upload = child_text(document.root_element(), "UploadId")
            .ok_or_else(|| anyhow!("no upload id"))?;

        let mut parts: Vec<(u32, String)> = Vec::new();
        let sent = (|| -> Result<()> {
            let mut done = 0u64;
            let mut buffer = vec![0u8; PART as usize];
            for number in 1.. {
                let mut filled = 0;
                while filled < buffer.len() {
                    let read = file.read(&mut buffer[filled..])?;
                    if read == 0 {
                        break;
                    }
                    filled += read;
                }
                if filled == 0 {
                    break;
                }
                let response = self.request(
                    "PUT",
                    Some(bucket),
                    key,
                    &[
                        ("partNumber", number.to_string()),
                        ("uploadId", upload.clone()),
                    ],
                    &[],
                    Body::Bytes(&buffer[..filled]),
                );
                let mut response = response?;
                Self::expect_ok(&mut response, key)?;
                let etag = response
                    .headers()
                    .get("etag")
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| anyhow!("no ETag for part {number}"))?
                    .to_owned();
                parts.push((number, etag));
                done += filled as u64;
                if !progress(done, Some(total)) {
                    return Err(Error::Cancelled.into());
                }
            }
            Ok(())
        })();
        if let Err(error) = sent {
            let _ = self.request(
                "DELETE",
                Some(bucket),
                key,
                &[("uploadId", upload.clone())],
                &[],
                Body::Empty,
            );
            return Err(error);
        }
        let mut xml = String::from("<CompleteMultipartUpload>");
        for (number, etag) in &parts {
            xml.push_str(&format!(
                "<Part><PartNumber>{number}</PartNumber><ETag>{}</ETag></Part>",
                escape_xml(etag)
            ));
        }
        xml.push_str("</CompleteMultipartUpload>");
        let mut response = self.request(
            "POST",
            Some(bucket),
            key,
            &[("uploadId", upload.clone())],
            &[],
            Body::Bytes(xml.as_bytes()),
        )?;
        Self::expect_ok(&mut response, key)?;
        let text = Self::read_text(&mut response).unwrap_or_default();
        if text.contains("<Error>") {
            let _ = self.request(
                "DELETE",
                Some(bucket),
                key,
                &[("uploadId", upload)],
                &[],
                Body::Empty,
            );
            bail!("the upload could not be completed");
        }
        Ok(())
    }
}

/// `/bucket/some/key` → (`bucket`, `some/key`); the root has no bucket.
fn split(path: &str) -> Option<(String, String)> {
    let path = path.trim_start_matches('/');
    if path.is_empty() {
        return None;
    }
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    Some((bucket.to_owned(), key.to_owned()))
}

/// The prefix of a folder's content: `a/b/`, or nothing at the bucket's root.
fn folder_prefix(key: &str) -> String {
    let key = key.trim_matches('/');
    if key.is_empty() {
        String::new()
    } else {
        format!("{key}/")
    }
}

impl Remote for S3Remote {
    fn home(&mut self) -> Result<String> {
        Ok("/".to_owned())
    }

    fn list(&mut self, path: &str) -> Result<Vec<Entry>> {
        let Some((bucket, key)) = split(path) else {
            return self.buckets();
        };
        let mut entries = self.objects(&bucket, &folder_prefix(&key), true)?;
        super::sort(&mut entries);
        Ok(entries)
    }

    fn stat(&mut self, path: &str) -> Result<Entry> {
        let folder = |path: &str| Entry {
            name: super::name_of(path).to_owned(),
            path: path.trim_end_matches('/').to_owned(),
            kind: Kind::Folder,
            size: None,
            modified: None,
            permissions: None,
        };
        let Some((bucket, key)) = split(path) else {
            return Ok(folder("/"));
        };
        if key.trim_matches('/').is_empty() {
            return Ok(folder(path));
        }
        if !path.ends_with('/')
            && let Some(entry) = self.head(&bucket, &key, path)?
        {
            return Ok(entry);
        }
        // A prefix with something under it is a folder.
        let prefix = folder_prefix(&key);
        let mut response = self.request(
            "GET",
            Some(&bucket),
            "",
            &[
                ("list-type", "2".to_owned()),
                ("prefix", prefix),
                ("max-keys", "1".to_owned()),
            ],
            &[],
            Body::Empty,
        )?;
        Self::expect_ok(&mut response, path)?;
        let text = Self::read_text(&mut response)?;
        if text.contains("<Contents>") || text.contains("<CommonPrefixes>") {
            Ok(folder(path))
        } else {
            Err(Error::NotFound(path.to_owned()).into())
        }
    }

    fn download(&mut self, path: &str, local: &Path, progress: Progress<'_>) -> Result<()> {
        let (bucket, key) = split(path).ok_or_else(|| anyhow!("not a file"))?;
        let mut response = self.request("GET", Some(&bucket), &key, &[], &[], Body::Empty)?;
        Self::expect_ok(&mut response, path)?;
        let total = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        if let Some(dir) = local.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let partial = local.with_extension("part");
        let mut file = std::fs::File::create(&partial)?;
        let mut reader = response
            .into_body()
            .into_with_config()
            .limit(u64::MAX)
            .reader();
        let mut buffer = vec![0u8; 256 * 1024];
        let mut done = 0u64;
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            done += read as u64;
            if !progress(done, total) {
                drop(file);
                let _ = std::fs::remove_file(&partial);
                return Err(Error::Cancelled.into());
            }
        }
        file.flush()?;
        drop(file);
        std::fs::rename(&partial, local)?;
        Ok(())
    }

    fn upload(&mut self, local: &Path, path: &str, progress: Progress<'_>) -> Result<()> {
        let (bucket, key) = split(path).ok_or_else(|| anyhow!("choose a bucket first"))?;
        if key.is_empty() {
            bail!("choose a bucket first");
        }
        let mut file =
            std::fs::File::open(local).with_context(|| format!("opening {}", local.display()))?;
        let total = file.metadata()?.len();
        if total > PART {
            return self.upload_parts(&bucket, &key, &mut file, total, progress);
        }
        let mut bytes = Vec::with_capacity(total as usize);
        file.read_to_end(&mut bytes)?;
        if !progress(0, Some(total)) {
            return Err(Error::Cancelled.into());
        }
        self.put_object(&bucket, &key, &bytes)?;
        progress(total, Some(total));
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let (bucket, key) = split(from).ok_or_else(|| anyhow!("a bucket cannot be renamed"))?;
        let (to_bucket, to_key) = split(to).ok_or_else(|| anyhow!("a bucket cannot be renamed"))?;
        if key.is_empty() || to_key.is_empty() {
            bail!("a bucket cannot be renamed");
        }
        if self.head(&bucket, &key, from)?.is_some() {
            self.copy_key(&bucket, &key, &to_bucket, &to_key)?;
            return self.delete_key(&bucket, &key);
        }
        // A folder: every object under it, then the originals.
        let prefix = folder_prefix(&key);
        let target = folder_prefix(&to_key);
        let objects = self.objects(&bucket, &prefix, false)?;
        let mut keys: Vec<String> = objects
            .iter()
            .filter_map(|entry| split(&entry.path).map(|(_, key)| key))
            .collect();
        if self.head(&bucket, &prefix, from)?.is_some() {
            keys.push(prefix.clone());
        }
        for key in &keys {
            self.copy_key(
                &bucket,
                key,
                &to_bucket,
                &format!("{target}{}", &key[prefix.len()..]),
            )?;
        }
        for key in &keys {
            self.delete_key(&bucket, key)?;
        }
        Ok(())
    }

    fn delete(&mut self, path: &str, kind: Kind) -> Result<()> {
        let (bucket, key) = split(path).ok_or_else(|| anyhow!("nothing to delete"))?;
        if key.trim_matches('/').is_empty() {
            bail!("deleting a whole bucket is not offered here");
        }
        if kind != Kind::Folder {
            return self.delete_key(&bucket, &key);
        }
        let prefix = folder_prefix(&key);
        for entry in self.objects(&bucket, &prefix, false)? {
            if let Some((_, key)) = split(&entry.path) {
                let key = if entry.kind == Kind::Folder {
                    format!("{key}/")
                } else {
                    key
                };
                self.delete_key(&bucket, &key)?;
            }
        }
        self.delete_key(&bucket, &prefix)
    }

    fn create_folder(&mut self, path: &str) -> Result<()> {
        let (bucket, key) = split(path).ok_or_else(|| anyhow!("no name given"))?;
        if !key.trim_matches('/').is_empty() {
            return self.put_object(&bucket, &folder_prefix(&key), &[]);
        }
        // A bucket, in the connection's region.
        let region = self.region.clone();
        let body = if region == "us-east-1" {
            String::new()
        } else {
            format!(
                "<CreateBucketConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">\
                 <LocationConstraint>{}</LocationConstraint></CreateBucketConfiguration>",
                escape_xml(&region)
            )
        };
        let body = if body.is_empty() {
            Body::Empty
        } else {
            Body::Bytes(body.as_bytes())
        };
        let mut response = self.request("PUT", Some(&bucket), "", &[], &[], body)?;
        Self::expect_ok(&mut response, path)
    }

    fn share_link(&mut self, path: &str, seconds: u64) -> Result<Option<String>> {
        let (bucket, key) = split(path).ok_or_else(|| anyhow!("not a file"))?;
        if key.is_empty() {
            bail!("not a file");
        }
        let address = self.address(Some(&bucket), &key);
        let query = presign(&Presigning {
            host: &address.host,
            canonical_uri: &address.canonical_uri,
            region: self.region_of(Some(&bucket)),
            access_key: &self.access_key,
            secret_key: &self.secret_key,
            amz_date: &amz_date(crate::now_ms()),
            seconds: seconds.clamp(1, MAX_LINK),
        });
        Ok(Some(format!("{}?{query}", address.url)))
    }
}

/// What a presigned link is made of.
struct Presigning<'a> {
    host: &'a str,
    canonical_uri: &'a str,
    region: &'a str,
    access_key: &'a str,
    secret_key: &'a str,
    amz_date: &'a str,
    seconds: u64,
}

/// The query of a presigned GET (Signature Version 4 in the query string).
fn presign(signing: &Presigning) -> String {
    let date = &signing.amz_date[..8];
    let scope = format!("{date}/{}/s3/aws4_request", signing.region);
    let query = vec![
        ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
        (
            "X-Amz-Credential",
            format!("{}/{scope}", signing.access_key),
        ),
        ("X-Amz-Date", signing.amz_date.to_owned()),
        ("X-Amz-Expires", signing.seconds.to_string()),
        ("X-Amz-SignedHeaders", "host".to_owned()),
    ];
    let canonical = canonical_query(&query);
    let request = format!(
        "GET\n{}\n{canonical}\nhost:{}\n\nhost\nUNSIGNED-PAYLOAD",
        signing.canonical_uri, signing.host
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        signing.amz_date,
        hex(&Sha256::digest(request.as_bytes()))
    );
    let mut key = hmac(
        format!("AWS4{}", signing.secret_key).as_bytes(),
        date.as_bytes(),
    );
    for part in [signing.region, "s3", "aws4_request"] {
        key = hmac(&key, part.as_bytes());
    }
    let signature = hex(&hmac(&key, string_to_sign.as_bytes()));
    format!("{canonical}&X-Amz-Signature={signature}")
}

/// Sorted and percent-encoded, as Signature Version 4 wants it.
fn canonical_query(query: &[(&str, String)]) -> String {
    let mut pairs: Vec<(String, String)> = query
        .iter()
        .map(|(name, value)| (encode_component(name), encode_component(value)))
        .collect();
    pairs.sort();
    pairs
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// Everything but the unreserved characters, slashes included.
fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn child_text(node: roxmltree::Node, name: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
        .and_then(|child| child.text())
        .map(str::to_owned)
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The type a browser serves an object with: what matters on a bucket
/// behind a CDN.
fn content_type(key: &str) -> &'static str {
    let extension = key
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        _ => "application/octet-stream",
    }
}

/// `2009-10-12T17:50:30.000Z` → Unix seconds.
fn parse_iso8601(text: &str) -> Option<i64> {
    let text = text.trim();
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    let hour: i64 = text.get(11..13)?.parse().ok()?;
    let minute: i64 = text.get(14..16)?.parse().ok()?;
    let second: i64 = text.get(17..19)?.parse().ok()?;
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// `Wed, 12 Oct 2009 17:50:00 GMT` → Unix seconds.
fn parse_http_date(text: &str) -> Option<i64> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    let [_, day, month, year, time, ..] = parts[..] else {
        return None;
    };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS.iter().position(|name| *name == month)? as u32 + 1;
    let mut clock = time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    Some(
        days_from_civil(year.parse().ok()?, month, day.parse().ok()?) * 86_400
            + hour * 3600
            + minute * 60
            + second,
    )
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let month = i64::from(month);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of AWS's documentation ("Authenticating Requests: Using
    /// Query Parameters").
    #[test]
    fn presigns_like_the_aws_example() {
        let query = presign(&Presigning {
            host: "examplebucket.s3.amazonaws.com",
            canonical_uri: "/test.txt",
            region: "us-east-1",
            access_key: "AKIAIOSFODNN7EXAMPLE",
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            amz_date: "20130524T000000Z",
            seconds: 86400,
        });
        assert!(
            query.ends_with(
                "X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"
            ),
            "{query}"
        );
        assert!(query.contains(
            "X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request"
        ));
    }

    #[test]
    fn dates_read_back() {
        assert_eq!(parse_iso8601("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_iso8601("2013-05-24T00:00:00Z"), Some(1_369_353_600));
        assert_eq!(
            parse_http_date("Fri, 24 May 2013 00:00:00 GMT"),
            Some(1_369_353_600)
        );
        assert_eq!(parse_http_date("garbage"), None);
    }

    #[test]
    fn paths_name_buckets_and_keys() {
        assert_eq!(split("/"), None);
        assert_eq!(split("/b"), Some(("b".to_owned(), String::new())));
        assert_eq!(
            split("/b/a/c.txt"),
            Some(("b".to_owned(), "a/c.txt".to_owned()))
        );
        assert_eq!(folder_prefix(""), "");
        assert_eq!(folder_prefix("a/b"), "a/b/");
        assert_eq!(
            canonical_query(&[("prefix", "a b/".to_owned()), ("list-type", "2".to_owned())]),
            "list-type=2&prefix=a%20b%2F"
        );
        assert_eq!(content_type("site/index.HTML"), "text/html; charset=utf-8");
    }

    fn remote(endpoint: &str, path_style: bool) -> S3Remote {
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        S3Remote::new(
            crate::http::agent(provider, "test"),
            endpoint,
            "",
            "a",
            "b",
            path_style,
        )
    }

    #[test]
    fn addresses_follow_the_connection() {
        let wasabi = remote("s3.eu-west-2.wasabisys.com", true);
        assert_eq!(
            wasabi.address(None, "").url,
            "https://s3.eu-west-2.wasabisys.com/"
        );
        assert_eq!(
            wasabi.address(Some("cdn.example.com"), "a b.txt").url,
            "https://s3.eu-west-2.wasabisys.com/cdn.example.com/a%20b.txt"
        );
        let virtual_host = remote("https://minio.example.com", false);
        assert_eq!(
            virtual_host.address(Some("mine"), "k").host,
            "mine.minio.example.com"
        );
    }

    /// Against a real server: `S3V_TEST_S3_FILES=endpoint,access,secret`
    /// (the RustFS container of `scripts/dev-run.ps1`); buckets are made and
    /// removed.
    #[test]
    #[ignore]
    fn a_live_bucket_is_browsed_and_changed() {
        let spec =
            std::env::var("S3V_TEST_S3_FILES").expect("S3V_TEST_S3_FILES=endpoint,access,secret");
        let parts: Vec<&str> = spec.split(',').collect();
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let mut s3 = S3Remote::new(
            crate::http::agent(provider, "test"),
            parts[0],
            "",
            parts[1],
            parts[2],
            true,
        );
        let bucket = format!("ffphone-{}", crate::doc::new_device_id());
        let root = format!("/{bucket}");
        s3.create_folder(&root).unwrap();
        assert!(
            s3.list("/")
                .unwrap()
                .iter()
                .any(|entry| entry.name == bucket)
        );

        let dir = std::env::temp_dir().join(format!("ffphone-s3-{}", crate::doc::new_device_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let small = dir.join("small.txt");
        std::fs::write(&small, b"hello").unwrap();
        let big = dir.join("big.bin");
        let data: Vec<u8> = (0..(PART + 1234) as usize)
            .map(|i| (i % 251) as u8)
            .collect();
        std::fs::write(&big, &data).unwrap();

        s3.create_folder(&format!("{root}/docs")).unwrap();
        s3.upload(&small, &format!("{root}/docs/small.txt"), &mut |_, _| true)
            .unwrap();
        let mut calls = 0;
        s3.upload(&big, &format!("{root}/docs/big.bin"), &mut |_, _| {
            calls += 1;
            true
        })
        .unwrap();
        assert!(calls >= 2, "the big file went up in parts");

        let listing = s3.list(&format!("{root}/docs")).unwrap();
        let names: Vec<&str> = listing.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["big.bin", "small.txt"]);
        assert_eq!(listing[0].size, Some(PART + 1234));
        assert_eq!(s3.list(&root).unwrap()[0].kind, Kind::Folder);
        assert_eq!(s3.stat(&format!("{root}/docs")).unwrap().kind, Kind::Folder);

        let back = dir.join("back.bin");
        s3.download(&format!("{root}/docs/big.bin"), &back, &mut |_, _| true)
            .unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), data);
        let cancelled = s3.download(
            &format!("{root}/docs/big.bin"),
            &dir.join("x"),
            &mut |done, _| done < 1024,
        );
        assert!(matches!(
            cancelled.unwrap_err().downcast_ref::<Error>(),
            Some(Error::Cancelled)
        ));

        s3.rename(&format!("{root}/docs"), &format!("{root}/moved"))
            .unwrap();
        assert!(s3.list(&format!("{root}/docs")).unwrap().is_empty());
        assert_eq!(s3.list(&format!("{root}/moved")).unwrap().len(), 2);
        let link = s3
            .share_link(&format!("{root}/moved/small.txt"), 600)
            .unwrap()
            .unwrap();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut answer = agent.get(&link).call().unwrap();
        assert_eq!(answer.body_mut().read_to_string().unwrap(), "hello");

        s3.delete(&format!("{root}/moved"), Kind::Folder).unwrap();
        assert!(s3.list(&root).unwrap().is_empty());
        let _ = s3.request("DELETE", Some(&bucket), "", &[], &[], Body::Empty);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
