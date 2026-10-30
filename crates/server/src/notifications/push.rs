//! Browser push (docs/STACK.md 2.8): the server's VAPID key, and the queued task that pushes a
//! digest or a test notification to one of the user's devices. web-push-native encrypts a push (RFC 8291); the VAPID token that
//! identifies the server to the push service (RFC 8292) is signed here, with p256.

use async_trait::async_trait;
use base64ct::{Base64UrlUnpadded, Encoding};
use cot::db::{Database, DatabaseBackend, LimitedString, query};
use cot::tasks::{Task, TaskContext, TaskRun};
use eventually_api as api;
use jiff::{SignedDuration, Timestamp};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use super::{digest, store, user_key};
use crate::access::foreign_key_id;
use crate::models::{Digest, PushDevice};

/// The name of the queued task that pushes to a device.
pub(crate) const TASK: &str = "eventually_notifications::push";

/// The server setting with the VAPID private key, as unpadded URL-safe base64.
const VAPID_KEY: &str = "vapid_private_key";

/// How many task titles a push shows.
const TITLES: usize = 3;

/// How long a VAPID token is good for; push services take up to 24 hours.
const TOKEN_LIFETIME: SignedDuration = SignedDuration::from_hours(12);

/// Generates the server's VAPID key on the first start (docs/STACK.md 2.8).
pub(crate) async fn ensure_key(db: &Database) -> cot::Result<()> {
    if store::get(db, VAPID_KEY).await?.is_none() {
        let key = loop {
            let mut bytes = [0; 32];
            getrandom::fill(&mut bytes).expect("the OS gives random bytes");
            // all but a vanishing share of 32-byte strings are valid keys
            if let Ok(key) = SigningKey::from_slice(&bytes) {
                break key;
            }
        };
        store::set(
            db,
            VAPID_KEY,
            Base64UrlUnpadded::encode_string(&key.to_bytes()),
        )
        .await?;
    }
    Ok(())
}

/// The server's VAPID key.
pub(crate) async fn key_pair<DB: DatabaseBackend>(db: DB) -> cot::Result<SigningKey> {
    let stored = store::get(db, VAPID_KEY)
        .await?
        .ok_or_else(|| cot::Error::internal(PushError("the VAPID key is missing".to_owned())))?;
    let bytes = Base64UrlUnpadded::decode_vec(&stored).map_err(cot::Error::internal)?;
    SigningKey::from_slice(&bytes)
        .map_err(|error| cot::Error::internal(PushError(error.to_string())))
}

/// The public key browsers subscribe with, as an uncompressed point in unpadded URL-safe base64.
pub(crate) fn public_key(key: &SigningKey) -> String {
    Base64UrlUnpadded::encode_string(key.verifying_key().to_encoded_point(false).as_bytes())
}

/// The `Authorization` header of a push to `endpoint` (RFC 8292): a token signed with the
/// server's key, for the endpoint's origin, that names `contact` and expires a while after `now`,
/// and the server's public key.
fn vapid(key: &SigningKey, endpoint: &cot::http::Uri, contact: &str, now: Timestamp) -> String {
    let encode =
        |json: serde_json::Value| Base64UrlUnpadded::encode_string(json.to_string().as_bytes());
    let origin = format!(
        "{}://{}",
        endpoint.scheme_str().unwrap_or("https"),
        endpoint
            .authority()
            .map_or("", cot::http::uri::Authority::as_str)
    );
    let expires = now.as_second().saturating_add(TOKEN_LIFETIME.as_secs());
    let unsigned = format!(
        "{}.{}",
        encode(serde_json::json!({ "typ": "JWT", "alg": "ES256" })),
        encode(serde_json::json!({ "aud": origin, "exp": expires, "sub": contact })),
    );
    let signature: Signature = key.sign(unsigned.as_bytes());
    let token = format!(
        "{unsigned}.{}",
        Base64UrlUnpadded::encode_string(&signature.to_bytes())
    );
    format!("vapid t={token}, k={}", public_key(key))
}

/// A push subscription's keys, checked.
pub(crate) fn keys(keys: &api::PushKeys) -> Option<(PublicKey, Auth)> {
    let p256dh = Base64UrlUnpadded::decode_vec(&keys.p256dh).ok()?;
    let auth = Base64UrlUnpadded::decode_vec(&keys.auth).ok()?;
    let public = PublicKey::from_sec1_bytes(&p256dh).ok()?;
    (auth.len() == 16).then(|| (public, Auth::clone_from_slice(&auth)))
}

/// What a queued push pushes, and where to: the payload of [`TASK`]. Each device gets its own
/// run, so a device that fails is retried without pushing to the others again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "push", rename_all = "snake_case")]
pub(crate) enum Push {
    /// A digest that went out.
    Digest { device: i64, digest: i64 },
    /// A test notification the user asked for.
    Test { device: i64 },
}

impl Push {
    fn device(self) -> i64 {
        match self {
            Self::Digest { device, .. } | Self::Test { device } => device,
        }
    }
}

/// Pushes a digest or a test notification to a device. A push service that no longer knows the
/// device's subscription has the device removed; any other failure is retried.
pub(crate) struct PushDigest {
    client: reqwest::Client,
    /// Who the push service can contact about the pushes: the server's public URL.
    contact: String,
}

impl PushDigest {
    pub(crate) fn new(contact: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            contact,
        }
    }
}

#[async_trait]
impl Task for PushDigest {
    fn name(&self) -> &'static str {
        TASK
    }

    async fn run(&self, context: &TaskContext<'_>) -> cot::Result<()> {
        let Ok(push) = context.payload::<Push>() else {
            // queued for the one subscription a user had before push devices
            return Ok(());
        };
        let db = context.project().database();
        let Some(device) = query!(PushDevice, $id == push.device()).get(db).await? else {
            return Ok(());
        };
        let message = match push {
            Push::Digest { digest, .. } => {
                let Some(digest) = query!(Digest, $id == digest).get(db).await? else {
                    return Ok(());
                };
                message(&digest::view(db, &digest).await?)
            }
            Push::Test { .. } => api::PushMessage::Test {
                device: device.name.as_str().to_owned(),
            },
        };
        let user_id = foreign_key_id(&device.user);
        let Some((public, auth)) = keys(&api::PushKeys {
            p256dh: device.p256dh.clone(),
            auth: device.auth.clone(),
        }) else {
            return Ok(());
        };
        let endpoint: cot::http::Uri = device
            .endpoint
            .parse()
            .map_err(|_| cot::Error::internal(PushError("the endpoint isn't a URL".to_owned())))?;
        let key = key_pair(db).await?;

        let body = serde_json::to_vec(&message).expect("messages always serialize");
        let authorization = vapid(
            &key,
            &endpoint,
            &self.contact,
            context.project().tasks().clock().now(),
        );
        let mut request = WebPushBuilder::new(endpoint, public, auth)
            .build(body)
            .map_err(|error| cot::Error::internal(PushError(error.to_string())))?;
        request.headers_mut().insert(
            cot::http::header::AUTHORIZATION,
            authorization.parse().map_err(cot::Error::internal)?,
        );
        let request = reqwest::Request::try_from(request).map_err(cot::Error::internal)?;
        let response = self
            .client
            .execute(request)
            .await
            .map_err(cot::Error::internal)?;

        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
            info!(
                user_id,
                device = device.name.as_str(),
                "the push subscription has expired; removing the device"
            );
            query!(PushDevice, $id == device.id).delete(db).await?;
            return Ok(());
        }
        if !status.is_success() {
            warn!(user_id, %status, "the push service refused a push");
            return Err(cot::Error::internal(PushError(format!(
                "the push service answered {status}"
            ))));
        }
        Ok(())
    }
}

/// What the push of a digest carries.
fn message(digest: &api::Digest) -> api::PushMessage {
    let mut titles: Vec<String> = Vec::new();
    for notice in &digest.notices {
        let title = match notice {
            api::Notice::DueSoon { task, .. }
            | api::Notice::Overdue { task, .. }
            | api::Notice::DeadlineMoved { task, .. }
            | api::Notice::Assigned { task, .. }
            | api::Notice::NewTask { task, .. }
            | api::Notice::Completed { task, .. } => Some(&task.title),
            api::Notice::Pacing { task, .. } => task.as_ref().map(|task| &task.title),
        };
        if let Some(title) = title
            && !titles.contains(title)
            && titles.len() < TITLES
        {
            titles.push(title.clone());
        }
    }
    api::PushMessage::Digest {
        digest_id: digest.id,
        slot: digest.slot,
        notices: u32::try_from(digest.notices.len()).unwrap_or(u32::MAX),
        titles,
    }
}

/// A push that couldn't be made.
#[derive(Debug, thiserror::Error)]
#[error("push: {0}")]
struct PushError(String);

/// A device's name as the user gave it, without the spaces around it; `None` unless it has 1 to
/// [`api::MAX_DEVICE_NAME_LENGTH`] characters.
pub(crate) fn device_name(
    name: &str,
) -> Option<LimitedString<{ crate::models::MAX_DEVICE_NAME_LENGTH }>> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > api::MAX_DEVICE_NAME_LENGTH {
        return None;
    }
    LimitedString::new(name).ok()
}

/// The API representation of a stored device.
pub(crate) fn view(device: &PushDevice) -> api::PushDevice {
    api::PushDevice {
        id: device.id.expect("stored devices have an ID"),
        name: device.name.as_str().to_owned(),
        endpoint: device.endpoint.clone(),
        created: device.created,
    }
}

/// Queues a push to each of `user_id`'s devices: the digest `digest`, or a test notification
/// when it's `None`. Returns how many devices it goes to.
pub(crate) async fn queue<DB: DatabaseBackend>(
    db: &mut DB,
    user_id: i64,
    digest: Option<i64>,
    now: Timestamp,
) -> cot::Result<u32> {
    let devices = query!(PushDevice, $user == user_key(user_id))
        .all(&mut *db)
        .await?;
    for device in &devices {
        let device = device.id.expect("stored devices have an ID");
        let push = match digest {
            Some(digest) => Push::Digest { device, digest },
            None => Push::Test { device },
        };
        let run = TaskRun::new(TASK, now).with_payload(&push)?;
        cot::tasks::db::queue(&mut *db, run).await?;
    }
    Ok(u32::try_from(devices.len()).unwrap_or(u32::MAX))
}

/// Whether `endpoint` is a URL a push can go to: `https://`, or `http://` on this machine, for
/// trying push out locally.
pub(crate) fn is_endpoint(endpoint: &str) -> bool {
    let Ok(uri) = endpoint.parse::<cot::http::Uri>() else {
        return false;
    };
    let host = uri.host().unwrap_or_default();
    match uri.scheme_str() {
        Some("https") => !host.is_empty(),
        Some("http") => matches!(host, "localhost" | "127.0.0.1" | "[::1]"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::VerifyingKey;
    use p256::ecdsa::signature::Verifier;

    use super::*;

    #[test]
    fn vapid_tokens_are_signed_for_the_endpoints_origin() {
        let key = SigningKey::from_slice(&[7; 32]).unwrap();
        let endpoint = "https://push.example.com:8443/send/abc".parse().unwrap();
        let now: Timestamp = "2026-11-09T07:00:00Z".parse().unwrap();
        let header = vapid(&key, &endpoint, "mailto:admin@example.com", now);

        let (token, public) = header
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(public, public_key(&key));
        let parts: Vec<&str> = token.split('.').collect();
        let decode = |part: &str| -> serde_json::Value {
            serde_json::from_slice(&Base64UrlUnpadded::decode_vec(part).unwrap()).unwrap()
        };
        assert_eq!(
            decode(parts[0]),
            serde_json::json!({ "typ": "JWT", "alg": "ES256" })
        );
        assert_eq!(
            decode(parts[1]),
            serde_json::json!({
                "aud": "https://push.example.com:8443",
                "exp": now.as_second() + 12 * 60 * 60,
                "sub": "mailto:admin@example.com",
            })
        );

        // the public key the browser subscribed with checks the signature
        let public = Base64UrlUnpadded::decode_vec(public).unwrap();
        let verifying = VerifyingKey::from_sec1_bytes(&public).unwrap();
        let signature =
            Signature::from_slice(&Base64UrlUnpadded::decode_vec(parts[2]).unwrap()).unwrap();
        let signed = format!("{}.{}", parts[0], parts[1]);
        assert!(verifying.verify(signed.as_bytes(), &signature).is_ok());
    }

    #[test]
    fn endpoints_are_https_or_this_machine() {
        assert!(is_endpoint("https://fcm.googleapis.com/fcm/send/abc"));
        assert!(is_endpoint("http://127.0.0.1:4000/push"));
        assert!(!is_endpoint("http://push.example.com/abc"));
        assert!(!is_endpoint("ftp://example.com"));
        assert!(!is_endpoint("not a url"));
    }
}
