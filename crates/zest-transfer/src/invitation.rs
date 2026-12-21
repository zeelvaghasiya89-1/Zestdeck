//! Explicit Web Drop invitations, shared by desktop and Android.
use reqwest::{redirect::Policy, Body, Client, Url};
use std::{net::Ipv4Addr, path::Path, time::Duration};
use tokio_util::io::ReaderStream;

#[derive(Clone)]
pub struct Invitation(Url);

impl Invitation {
    pub fn parse(input: &str) -> Option<Self> {
        let url = Url::parse(input.trim()).ok()?;
        let ip = url.host_str()?.parse::<Ipv4Addr>().ok()?;
        let token = url.query()?.strip_prefix("token=")?;
        if url.scheme() != "http"
            || !url.username().is_empty()
            || url.password().is_some()
            || !(ip.is_private() || ip.is_link_local() || ip.is_loopback())
            || url.port()? < 1024
            || url.path() != "/"
            || url.fragment().is_some()
            || token.len() != 32
            || !token.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self(url))
    }

    pub fn endpoint(&self) -> &str {
        self.0
            .as_str()
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or_default()
    }

    pub fn link(&self) -> &str {
        self.0.as_str()
    }

    /// Send only to the exact invited endpoint, even if a peer redirects.
    pub async fn upload(&self, path: &Path) -> Result<(), String> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid filename")?;
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|e| e.to_string())?;
        let size = file.metadata().await.map_err(|e| e.to_string())?.len();
        let mut url = self.0.clone();
        url.set_path("/upload");
        url.query_pairs_mut().append_pair("name", name);
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client
            .post(url)
            .header("content-length", size)
            .body(Body::wrap_stream(ReaderStream::new(file)))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if response.status() != reqwest::StatusCode::CREATED {
            return Err(format!("Peer returned {}", response.status()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start_group_drop_server;
    #[test]
    fn rejects_unrelated_links() {
        for url in [
            "https://example.org/",
            "http://192.168.1.2:9000/?token=abc",
            "http://8.8.8.8:4444/?token=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "http://user@192.168.1.1:9999/?token=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            assert!(Invitation::parse(url).is_none());
        }
    }

    #[tokio::test]
    async fn room_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox)?;
        let room = start_group_drop_server(
            vec![],
            None,
            inbox.clone(),
            "127.0.0.1:0".parse()?,
            "127.0.0.1",
        )
        .await?;
        let invite = Invitation::parse(&room.url).ok_or("invalid invitation")?;
        for (name, bytes) in [("empty.txt", vec![]), ("two + ü.bin", vec![42; 4194304])] {
            let path = root.join(name);
            std::fs::write(&path, &bytes)?;
            invite.upload(&path).await?;
            assert_eq!(std::fs::read(inbox.join(name))?, bytes);
            let invalid = room.url.replace(&room.token, &"0".repeat(32));
            assert!(Invitation::parse(&invalid)
                .ok_or("invalid format")?
                .upload(&path)
                .await
                .is_err());
        }
        room.shutdown();
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
