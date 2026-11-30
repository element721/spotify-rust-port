use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

pub const REDIRECT_URI: &str = "http://127.0.0.1:4381/callback";
const SCOPES: &str = "streaming user-read-private user-library-read user-library-modify playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public user-read-playback-state user-modify-playback-state";

// Intentionally not Debug/Serialize: bearer credentials must not enter logs or settings.
pub struct Auth {
    pub client_id: String,
    access: String,
    refresh: String,
    expires: Instant,
}
#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}
fn credential(client_id: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(
        "dev.olivia.resonance.spotify",
        client_id,
    )?)
}
pub fn forget(client_id: &str) -> Result<()> {
    match credential(client_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
fn token_request(client: &Client, form: &[(&str, &str)]) -> Result<TokenReply> {
    let response = client
        .post("https://accounts.spotify.com/api/token")
        .form(form)
        .send()?;
    if !response.status().is_success() {
        bail!(
            "Spotify sign-in expired or was rejected (HTTP {}). Sign in again.",
            response.status().as_u16()
        );
    }
    Ok(response.json()?)
}
impl Auth {
    pub fn restore(client: &Client, client_id: &str) -> Result<Self> {
        let refresh = credential(client_id)?
            .get_password()
            .context("No saved sign-in")?;
        let mut auth = Self {
            client_id: client_id.into(),
            access: String::new(),
            refresh,
            expires: Instant::now(),
        };
        auth.refresh(client)?;
        Ok(auth)
    }
    pub fn login(client: &Client, client_id: &str) -> Result<(Self, Option<String>)> {
        if client_id.len() != 32 || !client_id.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("Enter the 32-character Client ID from your Spotify developer app.");
        }
        let listener = TcpListener::bind("127.0.0.1:4381").context("Sign-in port 4381 is busy")?;
        listener.set_nonblocking(true)?;
        let verifier = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
        let mut url = url::Url::parse("https://accounts.spotify.com/authorize")?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("scope", SCOPES),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
            ("state", &state),
        ]);
        open::that(url.as_str()).context("Could not open your browser for sign-in")?;
        let deadline = Instant::now() + Duration::from_secs(180);
        let code = loop {
            if Instant::now() >= deadline {
                bail!("Sign-in timed out. Click Sign in to try again.");
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                    let mut line = String::new();
                    // Bound incoming requests, including clients that omit a newline.
                    use std::io::Read;
                    let _ = BufReader::new((&stream).take(8192)).read_line(&mut line);
                    let parsed = callback_code(&line, &state);
                    let (status, body) = match &parsed {
                        Ok(_) => ("200 OK", "Signed in to Resonance. You can close this tab."),
                        Err(_) => (
                            "400 Bad Request",
                            "Invalid or declined sign-in. Return to Resonance.",
                        ),
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    match parsed {
                        Ok(code) => break code,
                        Err(e) if e.to_string() == "Spotify sign-in was declined" => return Err(e),
                        Err(_) => continue,
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(80))
                }
                Err(e) => return Err(e.into()),
            }
        };
        let reply = token_request(
            client,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", client_id),
                ("redirect_uri", REDIRECT_URI),
                ("code", &code),
                ("code_verifier", &verifier),
            ],
        )?;
        let auth = Self {
            client_id: client_id.into(),
            access: reply.access_token,
            refresh: reply
                .refresh_token
                .context("Spotify returned no refresh token")?,
            expires: Instant::now() + Duration::from_secs(reply.expires_in.saturating_sub(60)),
        };
        let warning = credential(client_id).and_then(|e| e.set_password(&auth.refresh).map_err(Into::into))
            .err().map(|_| "Signed in for this session. The system credential store could not save your sign-in.".into());
        Ok((auth, warning))
    }
    pub fn token(&mut self, client: &Client) -> Result<&str> {
        if Instant::now() >= self.expires {
            self.refresh(client)?;
        }
        Ok(&self.access)
    }
    fn refresh(&mut self, client: &Client) -> Result<()> {
        let reply = token_request(
            client,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &self.refresh),
                ("client_id", &self.client_id),
            ],
        )?;
        self.access = reply.access_token;
        self.expires = Instant::now() + Duration::from_secs(reply.expires_in.saturating_sub(60));
        if let Some(refresh) = reply.refresh_token {
            self.refresh = refresh;
            credential(&self.client_id)?.set_password(&self.refresh)?;
        }
        Ok(())
    }
}

fn callback_code(request: &str, expected_state: &str) -> Result<String> {
    let parts: Vec<_> = request.split_whitespace().collect();
    if parts.len() != 3 || parts[0] != "GET" || !parts[1].starts_with("/callback?") {
        bail!("Invalid callback");
    }
    let url = url::Url::parse(&format!("http://127.0.0.1:4381{}", parts[1]))?;
    let pairs: std::collections::HashMap<_, _> = url.query_pairs().collect();
    if pairs.get("state").map(|v| v.as_ref()) != Some(expected_state) {
        bail!("Sign-in state mismatch");
    }
    if pairs.contains_key("error") {
        bail!("Spotify sign-in was declined");
    }
    pairs
        .get("code")
        .filter(|c| !c.is_empty())
        .map(|c| c.to_string())
        .context("Missing sign-in code")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_forged_and_wrong_path_callbacks() {
        assert!(callback_code("GET /callback?code=x&state=wrong HTTP/1.1", "right").is_err());
        assert!(callback_code("GET /other?code=x&state=right HTTP/1.1", "right").is_err());
        assert!(callback_code("GET /callback?state=right HTTP/1.1", "right").is_err());
        assert_eq!(
            callback_code("GET /callback?code=a%2Bb&state=right HTTP/1.1", "right").unwrap(),
            "a+b"
        );
        assert!(
            callback_code(
                "GET /callback?error=access_denied&state=right HTTP/1.1",
                "right"
            )
            .is_err()
        );
    }
}
