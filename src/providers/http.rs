//! JSON-over-HTTP helper shared by the API based providers.

use serde_json::Value;

use crate::providers::provider::ApiError;

/// The text of a JSON value, empty when it is something else or missing.
pub fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// GET `url` and parse the JSON body. Status codes map to `ApiError` the way the sync logic
/// expects: 401 -> `Unauthorized`, 410 -> `Gone`, other failures -> `Http` with the API's
/// `error.message` when it has one (Google and Microsoft Graph both use that shape).
pub async fn get_json(http: &reqwest::Client, bearer: Option<&str>, url: &str, query: &[(&str, String)]) -> Result<Value, ApiError> {
    get_json_with(http, bearer, url, query, &[]).await
}

/// `get_json` with extra request headers.
pub async fn get_json_with(http: &reqwest::Client, bearer: Option<&str>, url: &str, query: &[(&str, String)], headers: &[(&str, &str)]) -> Result<Value, ApiError> {
    let mut req = http.get(url);
    // An empty list would still rewrite the address of a next-page link.
    if !query.is_empty() {
        req = req.query(query);
    }
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    if let Some(token) = bearer {
        req = req.bearer_auth(token);
    }
    let resp = req.send().await.map_err(|e| ApiError::Network(e.without_url().to_string()))?;
    let status = resp.status().as_u16();
    match status {
        200 => resp.json::<Value>().await.map_err(|e| ApiError::Other(crate::t!("bad response: {}", e))),
        401 => Err(ApiError::Unauthorized),
        410 => Err(ApiError::Gone),
        _ => {
            let body = resp.text().await.unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
                .unwrap_or_default();
            Err(ApiError::Http(status, msg))
        }
    }
}
