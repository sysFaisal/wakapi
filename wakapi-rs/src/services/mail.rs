//! Async SMTP mail delivery service (port of Go `services/mail/`).
//!
//! Uses `tokio::net::TcpStream` + `tokio-rustls` (no extra crate beyond what
//! `Cargo.lock` already ships). Supports plain SMTP, STARTTLS, implicit TLS
//! (port 465), and `AUTH PLAIN`. When `mail.enabled` is false, all sends are
//! logged and succeed as no-ops.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::config::{Config, MailConfig};
use crate::errors::AppError;
use crate::models::{SUMMARY_EDITOR, SUMMARY_LANGUAGE, SUMMARY_PROJECT, SummaryData, User};
use crate::utils::uuid_v4;

trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncStream for T {}

#[derive(Clone)]
pub struct MailService {
    cfg: MailConfig,
    public_url: String,
    base_path: String,
}

impl MailService {
    pub fn new(config: &Config) -> Self {
        Self {
            cfg: config.mail.clone(),
            public_url: config.public_url(),
            base_path: config.base_path().to_string(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.cfg.enabled
    }

    pub async fn send_password_reset(&self, user: &User, reset_token: &str) -> Result<(), AppError> {
        let Some(to) = user.email.as_deref().filter(|e| !e.is_empty()) else {
            return Err(AppError::BadRequest("user has no email address".to_string()));
        };
        let link = format!(
            "{}{}/reset-password?token={}",
            self.public_url, self.base_path, reset_token
        );
        let subject = "Password Reset";
        let body = format!(
            "Hi {},\n\n\
             You requested a password reset for your Wakapi account.\n\
             Use the link below to set a new password:\n\n\
             {}\n\n\
             If you did not request this, you can safely ignore this e-mail.\n",
            user.id, link
        );
        self.send(to, subject, &body).await
    }

    pub async fn send_import_notification(
        &self,
        user: &User,
        duration_sec: u64,
        num_heartbeats: i64,
    ) -> Result<(), AppError> {
        let Some(to) = user.email.as_deref().filter(|e| !e.is_empty()) else {
            return Ok(());
        };
        let subject = "WakaTime Import Finished";
        let body = format!(
            "Hi {},\n\n\
             Your WakaTime data import finished in {} seconds.\n\
             Imported {} new heartbeats.\n\n\
             View your dashboard at {}{}/\n",
            user.id, duration_sec, num_heartbeats, self.public_url, self.base_path
        );
        self.send(to, subject, &body).await
    }

    pub async fn send_wakatime_failure_notification(&self, user: &User) -> Result<(), AppError> {
        let Some(to) = user.email.as_deref().filter(|e| !e.is_empty()) else {
            return Ok(());
        };
        let subject = "WakaTime Integration Error";
        let body = format!(
            "Hi {},\n\n\
             Your WakaTime integration encountered an authorization error and was disabled.\n\
             Please reconnect under {}{}/settings?tab=integrations.\n",
            user.id, self.public_url, self.base_path
        );
        self.send(to, subject, &body).await
    }

    pub async fn send_report(&self, user: &User, summary: &SummaryData) -> Result<(), AppError> {
        let Some(to) = user.email.as_deref().filter(|e| !e.is_empty()) else {
            return Ok(());
        };
        let total_sec = summary.total_time_by(SUMMARY_PROJECT);
        let fmt_dur = |secs: i64| {
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            format!("{h}h {m}m")
        };
        let top_list = |items: &[crate::models::SummaryItem]| -> String {
            if items.is_empty() {
                return "  (none)\n".to_string();
            }
            items
                .iter()
                .take(5)
                .map(|i| format!("  - {}: {}\n", i.key, fmt_dur(i.total)))
                .collect()
        };
        let unsub = user
            .unsubscribe_token
            .as_deref()
            .filter(|t| !t.is_empty())
            .map(|t| {
                format!(
                    "\nUnsubscribe: {}{}/unsubscribe?token={}\n",
                    self.public_url, self.base_path, t
                )
            })
            .unwrap_or_default();

        let _ = (SUMMARY_LANGUAGE, SUMMARY_EDITOR);
        let subject = format!("Your weekly coding report ({})", fmt_dur(total_sec));
        let body = format!(
            "Hi {},\n\n\
             Here is your coding summary for the past 7 days.\n\
             Total time: {}\n\n\
             Top projects:\n{}\n\
             Top languages:\n{}\n\
             Top editors:\n{}\n\
             Dashboard: {}{}/\n{}",
            user.id,
            fmt_dur(total_sec),
            top_list(&summary.projects),
            top_list(&summary.languages),
            top_list(&summary.editors),
            self.public_url,
            self.base_path,
            unsub
        );
        self.send(to, &subject, &body).await
    }

    pub async fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), AppError> {
        if !self.cfg.enabled {
            tracing::debug!(
                "mail disabled; skipping email to={} subject={:?}",
                to,
                subject
            );
            return Ok(());
        }
        let host = self.cfg.smtp.host.trim();
        if host.is_empty() {
            return Err(AppError::Internal("mail.smtp.host is empty".to_string()));
        }
        let port = if self.cfg.smtp.port == 0 {
            587
        } else {
            self.cfg.smtp.port
        };
        let from_addr = extract_email_addr(&self.cfg.sender);
        let to_addr = extract_email_addr(to);
        if from_addr.is_empty() || to_addr.is_empty() {
            return Err(AppError::BadRequest("invalid sender or recipient email".to_string()));
        }

        let mime = build_mime_message(&self.cfg.sender, to, subject, body, &from_addr);
        let res = tokio::time::timeout(
            Duration::from_secs(20),
            smtp_send(
                host,
                port,
                self.cfg.smtp.tls,
                &self.cfg.smtp.username,
                &self.cfg.smtp.password,
                &from_addr,
                &to_addr,
                &mime,
            ),
        )
        .await;
        match res {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(AppError::Internal(format!("smtp error: {e}"))),
            Err(_) => Err(AppError::Internal("smtp request timed out".to_string())),
        }
    }
}

fn tls_connector() -> Result<TlsConnector, String> {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let config = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(root_store)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

#[allow(clippy::too_many_arguments)]
async fn smtp_send(
    host: &str,
    port: u16,
    use_tls: bool,
    username: &str,
    password: &str,
    from_addr: &str,
    to_addr: &str,
    mime_body: &str,
) -> Result<(), String> {
    let tcp = TcpStream::connect((host, port))
        .await
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;

    let server_name = ServerName::try_from(host.to_string())
        .map_err(|e| format!("invalid tls server name {host}: {e}"))?;

    let mut stream: Box<dyn AsyncStream> = if use_tls && port == 465 {
        let connector = tls_connector()?;
        let tls = connector
            .connect(server_name.clone(), tcp)
            .await
            .map_err(|e| format!("implicit tls failed: {e}"))?;
        Box::new(tls)
    } else {
        Box::new(tcp)
    };

    let mut reader = BufReader::new(&mut stream);
    expect_code(&mut reader, 220).await?;

    let ehlo_host = from_addr
        .split('@')
        .nth(1)
        .filter(|s| !s.is_empty())
        .unwrap_or("localhost");
    send_cmd(&mut reader, &format!("EHLO {ehlo_host}")).await?;
    expect_code(&mut reader, 250).await?;

    // Upgrade via STARTTLS when TLS requested on non-465 ports.
    if use_tls && port != 465 {
        send_cmd(&mut reader, "STARTTLS").await?;
        expect_code(&mut reader, 220).await?;
        drop(reader);
        let connector = tls_connector()?;
        let tls = connector
            .connect(server_name, stream)
            .await
            .map_err(|e| format!("starttls handshake failed: {e}"))?;
        stream = Box::new(tls);
        reader = BufReader::new(&mut stream);
        send_cmd(&mut reader, &format!("EHLO {ehlo_host}")).await?;
        expect_code(&mut reader, 250).await?;
    }

    if !username.is_empty() {
        let auth_plain = format!("\0{username}\0{password}");
        let encoded = STANDARD.encode(auth_plain.as_bytes());
        send_cmd(&mut reader, &format!("AUTH PLAIN {encoded}")).await?;
        expect_code(&mut reader, 235).await?;
    }

    send_cmd(&mut reader, &format!("MAIL FROM:<{from_addr}>")).await?;
    expect_code(&mut reader, 250).await?;

    send_cmd(&mut reader, &format!("RCPT TO:<{to_addr}>")).await?;
    expect_code(&mut reader, 250).await?;

    send_cmd(&mut reader, "DATA").await?;
    expect_code(&mut reader, 354).await?;

    let stuffed = dot_stuff(mime_body);
    let inner = reader.get_mut();
    inner
        .write_all(stuffed.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    inner
        .write_all(b"\r\n.\r\n")
        .await
        .map_err(|e| e.to_string())?;
    inner.flush().await.map_err(|e| e.to_string())?;
    expect_code(&mut reader, 250).await?;

    let _ = send_cmd(&mut reader, "QUIT").await;
    Ok(())
}

async fn send_cmd(reader: &mut BufReader<&mut Box<dyn AsyncStream>>, cmd: &str) -> Result<(), String> {
    let stream = reader.get_mut();
    stream
        .write_all(format!("{cmd}\r\n").as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stream.flush().await.map_err(|e| e.to_string())?;
    Ok(())
}

async fn expect_code(
    reader: &mut BufReader<&mut Box<dyn AsyncStream>>,
    expected: u16,
) -> Result<(), String> {
    let mut line = String::new();
    let mut last_line;
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err(format!("unexpected EOF waiting for SMTP {expected}"));
        }
        last_line = line.trim_end_matches(['\r', '\n']).to_string();
        let bytes = line.as_bytes();
        // Multi-line SMTP responses have '-' at index 3; final line has ' ' or EOL.
        if bytes.len() < 4 || bytes[3] != b'-' {
            break;
        }
    }
    let code: u16 = last_line
        .get(0..3)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if code != expected {
        return Err(format!("expected SMTP {expected}, got: {last_line}"));
    }
    Ok(())
}

pub fn extract_email_addr(raw: &str) -> String {
    let trimmed = raw.trim();
    if let (Some(start), Some(end)) = (trimmed.find('<'), trimmed.rfind('>')) {
        if end > start + 1 {
            return trimmed[start + 1..end].trim().to_string();
        }
    }
    trimmed.to_string()
}

pub fn dot_stuff(body: &str) -> String {
    body.replace("\r\n", "\n")
        .split('\n')
        .map(|line| {
            if line.starts_with('.') {
                format!(".{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

pub fn build_mime_message(
    from: &str,
    to: &str,
    subject: &str,
    body: &str,
    from_addr: &str,
) -> String {
    let domain = from_addr
        .split('@')
        .nth(1)
        .filter(|s| !s.is_empty())
        .unwrap_or("localhost");
    let date = chrono::Utc::now().to_rfc2822();
    let msg_id = format!("<{}@{}>", uuid_v4(), domain);
    format!(
        "From: {from}\r\n\
         To: {to}\r\n\
         Subject: {subject}\r\n\
         Date: {date}\r\n\
         Message-ID: {msg_id}\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         \r\n\
         {body}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_angle_addr_and_dot_stuffs() {
        assert_eq!(
            extract_email_addr("Wakapi <noreply@example.com>"),
            "noreply@example.com"
        );
        assert_eq!(extract_email_addr("u@example.com"), "u@example.com");
        assert_eq!(dot_stuff("hello\n.world\r\nend"), "hello\r\n..world\r\nend");
    }

    #[test]
    fn mime_contains_headers() {
        let m = build_mime_message(
            "Wakapi <a@b.com>",
            "u@c.com",
            "Hello",
            "Body text",
            "a@b.com",
        );
        assert!(m.contains("From: Wakapi <a@b.com>\r\n"));
        assert!(m.contains("To: u@c.com\r\n"));
        assert!(m.contains("Subject: Hello\r\n"));
        assert!(m.contains("\r\n\r\nBody text"));
    }

    #[tokio::test]
    async fn disabled_mail_is_noop() {
        let svc = MailService::new(&Config::default());
        assert!(!svc.is_enabled());
        assert!(svc.send("u@example.com", "sub", "body").await.is_ok());
    }
}
