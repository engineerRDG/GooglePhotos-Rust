use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::{rngs::OsRng, RngCore};
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::{BufRead, BufReader, Write}, net::TcpListener, path::Path, time::{Duration, Instant}};
use url::Url;
use crate::model::{Media, Source};

const API: &str = "https://photospicker.googleapis.com/v1";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/photospicker.mediaitems.readonly";
#[derive(Deserialize)]
struct Credentials { installed: Installed }
#[derive(Deserialize, Serialize)]
struct Installed { client_id: String, #[serde(default)] client_secret: String }
#[derive(Deserialize)]
struct Token { access_token: String, expires_in: u64, refresh_token: Option<String> }
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Session { pub id: String, pub picker_uri: Option<String>, #[serde(default)] pub media_items_set: bool }
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct Page { #[serde(default)] media_items: Vec<Picked>, next_page_token: Option<String> }
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct Picked { id: String, #[serde(default)] create_time: String, #[serde(rename="type")] kind: String, media_file: MediaFile }
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct MediaFile { base_url: String, #[serde(default)] filename: String }

pub fn http() -> Result<Client> {
    Ok(Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::none()).user_agent("GooglePhotosNative/0.2").build()?)
}
fn random_string() -> String { let mut b = [0u8;32]; OsRng.fill_bytes(&mut b); URL_SAFE_NO_PAD.encode(b) }
fn checked(r: Response) -> Result<Response> {
    let status = r.status();
    if !status.is_success() { bail!("Google retornou HTTP {}. Confira permissões, sessão e conexão.", status.as_u16()); }
    Ok(r)
}
fn read_callback(listener: TcpListener, state: &str) -> Result<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut socket, _)) => {
                socket.set_read_timeout(Some(Duration::from_secs(3)))?;
                let mut line = String::new();
                let mut reader = BufReader::new(&socket);
                use std::io::Read;
                if reader.by_ref().take(8192).read_line(&mut line).is_err() { continue; }
                drop(reader);
                let Some(path) = line.strip_prefix("GET ").and_then(|s| s.split_whitespace().next()) else { continue; };
                let Ok(url) = Url::parse(&format!("http://127.0.0.1{path}")) else { continue; };
                if url.path() != "/oauth2callback" { continue; }
                let q: std::collections::HashMap<_,_> = url.query_pairs().into_owned().collect();
                if q.get("state").map(String::as_str) != Some(state) { continue; }
                let code = q.get("code").cloned();
                let body = if code.is_some() { "Autorizacao recebida. Volte ao aplicativo." } else { "Autorizacao cancelada." };
                let _ = write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);
                return code.ok_or_else(|| anyhow!("Autorização negada ou cancelada."));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.into()),
        }
    }
    bail!("Tempo de autenticação esgotado; tente novamente.")
}

#[derive(Serialize, Deserialize)]
struct SavedLogin { credentials: Installed, refresh_token: String }
#[cfg(windows)]
fn vault() -> Result<keyring::Entry> { Ok(keyring::Entry::new("GooglePhotosNative", "oauth-v2")?) }

pub fn forget_login() -> Result<()> {
    #[cfg(windows)] { match vault()?.delete_credential() { Ok(()) | Err(keyring::Error::NoEntry) => {}, Err(e) => return Err(e.into()) } }
    Ok(())
}
pub struct Google { http: Client, credentials: Installed, token: Token, expires: Instant }
impl Google {
    pub fn login(path: &Path, http: Client) -> Result<Self> {
        let c: Credentials = serde_json::from_slice(&std::fs::read(path)?).context("Escolha o JSON OAuth do tipo aplicativo para computador")?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let redirect = format!("http://127.0.0.1:{}/oauth2callback", listener.local_addr()?.port());
        let state = random_string(); let verifier = random_string();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut auth = Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
        auth.query_pairs_mut().extend_pairs([("client_id", c.installed.client_id.as_str()),("redirect_uri", &redirect),
            ("response_type","code"),("scope",SCOPE),("state",&state),("code_challenge",&challenge),
            ("code_challenge_method","S256"),("access_type","offline"),("prompt","consent")]);
        open::that(auth.as_str()).context("Não foi possível abrir o navegador")?;
        let code = read_callback(listener, &state)?;
        let mut form = vec![("client_id", c.installed.client_id.as_str()),("code",code.as_str()),("code_verifier",verifier.as_str()),
            ("grant_type","authorization_code"),("redirect_uri",redirect.as_str())];
        if !c.installed.client_secret.is_empty() { form.push(("client_secret",&c.installed.client_secret)); }
        let token: Token = checked(http.post(TOKEN).form(&form).send()?)?.json()?;
        let expires = Instant::now() + Duration::from_secs(token.expires_in.saturating_sub(60));
        Ok(Self { http, credentials:c.installed, token, expires })
    }
    pub fn remember(&self) -> Result<()> {
        #[cfg(windows)] {
            let refresh = self.token.refresh_token.as_ref().ok_or_else(|| anyhow!("Google não retornou autorização offline"))?;
            let payload = serde_json::json!({"credentials": &self.credentials, "refresh_token": refresh});
            vault()?.set_password(&serde_json::to_string(&payload)?)?;
            Ok(())
        }
        #[cfg(not(windows))] { bail!("Login persistente disponível apenas no Windows") }
    }
    pub fn restore(http: Client) -> Result<Option<Self>> {
        #[cfg(windows)] {
            let raw = match vault()?.get_password() { Ok(s) => s, Err(keyring::Error::NoEntry) => return Ok(None), Err(e) => return Err(e.into()) };
            let s: SavedLogin = serde_json::from_str(&raw)?;
            let mut g = Self { http, credentials:s.credentials, token:Token{access_token:String::new(), expires_in:0, refresh_token:Some(s.refresh_token)}, expires:Instant::now() };
            g.access()?;
            g.remember()?;
            Ok(Some(g))
        }
        #[cfg(not(windows))] { let _ = http; Ok(None) }
    }
    fn access(&mut self) -> Result<String> {
        if Instant::now() >= self.expires {
            let refresh = self.token.refresh_token.clone().ok_or_else(|| anyhow!("Token expirado. Faça login novamente."))?;
            let mut form = vec![("client_id",self.credentials.client_id.as_str()),("grant_type","refresh_token"),("refresh_token",refresh.as_str())];
            if !self.credentials.client_secret.is_empty() { form.push(("client_secret",&self.credentials.client_secret)); }
            let mut token: Token = checked(self.http.post(TOKEN).form(&form).send()?)?.json()?;
            if token.refresh_token.is_none() { token.refresh_token=Some(refresh); }
            self.expires=Instant::now()+Duration::from_secs(token.expires_in.saturating_sub(60)); self.token=token;
        }
        Ok(self.token.access_token.clone())
    }
    pub fn create(&mut self) -> Result<Session> {
        let t=self.access()?;
        Ok(checked(self.http.post(format!("{API}/sessions")).bearer_auth(t).json(&serde_json::json!({})).send()?)?.json()?)
    }
    fn session_url(id: &str) -> Result<Url> {
        let mut u=Url::parse(&format!("{API}/sessions/"))?;
        u.path_segments_mut().map_err(|_| anyhow!("URL inválida"))?.pop_if_empty().push(id); Ok(u)
    }
    pub fn get(&mut self,id:&str) -> Result<Session> {
        let t=self.access()?; Ok(checked(self.http.get(Self::session_url(id)?).bearer_auth(t).send()?)?.json()?)
    }
    pub fn delete(&mut self,id:&str) -> Result<()> {
        let t=self.access()?; checked(self.http.delete(Self::session_url(id)?).bearer_auth(t).send()?)?; Ok(())
    }
    pub fn list(&mut self,id:&str,next:Option<&str>) -> Result<(Vec<Media>,Option<String>)> {
        let t=self.access()?;
        let mut req=self.http.get(format!("{API}/mediaItems")).bearer_auth(t).query(&[("sessionId",id),("pageSize","100")]);
        if let Some(p)=next { req=req.query(&[("pageToken",p)]); }
        let page:Page=checked(req.send()?)?.json()?;
        Ok((page.media_items.into_iter().map(|m| Media { id:m.id, name:m.media_file.filename, date:m.create_time, folder:String::new(), video:m.kind=="VIDEO", source:Source::Cloud(m.media_file.base_url) }).collect(),page.next_page_token))
    }
    pub fn media(&mut self,base:&str,suffix:&str) -> Result<Response> {
        let u=media_url(base,suffix)?; let t=self.access()?;
        { let mut req=self.http.get(u).bearer_auth(t); if matches!(suffix,"=d"|"=dv"){req=req.timeout(Duration::from_secs(1800));} checked(req.send()?) }
    }
}
fn media_url(base:&str,suffix:&str)->Result<Url> {
    let u=Url::parse(base)?;
    let host=u.host_str().unwrap_or("");
    if u.scheme()!="https" || !host.ends_with(".googleusercontent.com") || !u.username().is_empty() || u.password().is_some() || u.port().is_some() || u.query().is_some() || u.fragment().is_some() { bail!("URL de mídia não autorizada"); }
    Ok(Url::parse(&format!("{base}{suffix}"))?)
}
#[cfg(test)] mod tests { use super::*;
    #[test] fn urls_are_restricted() { assert!(media_url("https://lh3.googleusercontent.com/a","=w256-h256").is_ok()); assert!(media_url("https://googleusercontent.com.evil.test/a","=d").is_err()); assert!(media_url("http://lh3.googleusercontent.com/a","=d").is_err()); }
    #[test] fn pkce_length() { assert_eq!(random_string().len(),43); }
}
