use crate::rabbit::RabbitError;
use crate::rabbit::types::{Overview, Queue};

#[derive(Clone)]
pub struct MgmtClient {
    http: reqwest::Client,
    base_url: String,
    vhost: String,
    username: String,
    password: String,
}

impl MgmtClient {
    pub fn new(base_url: &str, vhost: &str, username: &str, password: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            vhost: vhost.to_string(),
            username: username.to_string(),
            password: password.to_string(),
        }
    }

    fn queues_url(&self) -> String {
        format!("{}/api/queues/{}", self.base_url, encode_vhost(&self.vhost))
    }

    pub async fn list_queues(&self) -> Result<Vec<Queue>, RabbitError> {
        let response = self
            .http
            .get(self.queues_url())
            .basic_auth(&self.username, Some(&self.password))
            .send()
            .await?
            .error_for_status()?;
        let queues = response.json::<Vec<Queue>>().await?;
        Ok(queues)
    }

    fn overview_url(&self) -> String {
        format!("{}/api/overview", self.base_url)
    }

    pub async fn overview(&self) -> Result<Overview, RabbitError> {
        let response = self
            .http
            .get(self.overview_url())
            .basic_auth(&self.username, Some(&self.password))
            .send()
            .await?
            .error_for_status()?;
        let overview = response.json::<Overview>().await?;
        Ok(overview)
    }
}

fn encode_vhost(vhost: &str) -> String {
    let mut encoded = String::with_capacity(vhost.len());
    for byte in vhost.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_vhost_is_percent_encoded_in_url() {
        let client = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        assert_eq!(client.queues_url(), "http://localhost:15672/api/queues/%2F");
    }

    #[test]
    fn named_vhost_is_percent_encoded_in_url() {
        let client = MgmtClient::new("http://localhost:15672", "my/host", "guest", "guest");
        assert_eq!(
            client.queues_url(),
            "http://localhost:15672/api/queues/my%2Fhost"
        );
    }

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn list_queues_reaches_the_broker() {
        let client = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let queues = client.list_queues().await.expect("list_queues failed");
        let _ = queues.len();
    }

    #[test]
    fn overview_url_has_no_vhost_segment() {
        let client = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        assert_eq!(client.overview_url(), "http://localhost:15672/api/overview");
    }

    #[tokio::test]
    #[ignore = "requires the docker compose broker on localhost"]
    async fn overview_reports_a_version() {
        let client = MgmtClient::new("http://localhost:15672", "/", "guest", "guest");
        let overview = client.overview().await.expect("overview failed");
        assert!(
            !overview.rabbitmq_version.is_empty(),
            "expected a non-empty rabbitmq_version"
        );
    }
}
