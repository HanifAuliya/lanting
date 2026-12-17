//! Akses internet yang bisa diganti di tes.
//!
//! Semua permintaan bersifat blocking (menunggu sampai selesai). Aplikasi menjalankannya di thread terpisah
//! supaya tampilan tidak macet; Core sendiri tidak perlu tahu soal thread.

use std::fmt;
use std::time::Duration;

/// Kenapa sebuah permintaan gagal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// Server menjawab dengan kode error (misalnya 404 atau 503).
    Status(u16),
    /// Tidak sampai ke server: offline, DNS, timeout, dan sejenisnya.
    Network(String),
    /// Jawaban server tidak bisa dibaca.
    Parse(String),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(code) => write!(f, "server menjawab {code}"),
            Self::Network(reason) => write!(f, "tidak tersambung: {reason}"),
            Self::Parse(reason) => write!(f, "jawaban tidak terbaca: {reason}"),
        }
    }
}

impl std::error::Error for HttpError {}

/// Mengambil teks dari sebuah URL. Tes memakai versi palsu; aplikasi memakai [`UreqClient`].
pub trait HttpGet: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError>;
}

impl<T: HttpGet + ?Sized> HttpGet for &T {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        (**self).get(url, headers)
    }
}

impl<T: HttpGet + ?Sized> HttpGet for std::sync::Arc<T> {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        (**self).get(url, headers)
    }
}

/// Ambil JSON lalu ubah ke tipe Rust.
pub fn get_json<T: serde::de::DeserializeOwned>(
    http: &dyn HttpGet,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<T, HttpError> {
    let body = http.get(url, headers)?;
    serde_json::from_str(&body).map_err(|e| HttpError::Parse(e.to_string()))
}

/// Teks untuk dimasukkan ke URL (`Olivia Rodrigo` menjadi `Olivia%20Rodrigo`).
pub fn encode(text: &str) -> String {
    urlencoding::encode(text).into_owned()
}

/// Klien HTTP sungguhan (ureq + rustls). Selalu mengirim User-Agent Lanting,
/// karena LRCLIB dan GitHub meminta aplikasi memperkenalkan diri.
pub struct UreqClient {
    agent: ureq::Agent,
    user_agent: String,
}

impl UreqClient {
    pub fn new(version: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .build();
        Self {
            agent: config.into(),
            user_agent: format!("Lanting/{version} (https://github.com/HanifAuliya/lanting)"),
        }
    }
}

impl HttpGet for UreqClient {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        let mut request = self.agent.get(url).header("User-Agent", &self.user_agent);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request
            .call()
            .map_err(|e| HttpError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        if status >= 400 {
            return Err(HttpError::Status(status));
        }
        response
            .body_mut()
            .read_to_string()
            .map_err(|e| HttpError::Network(e.to_string()))
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use std::sync::Mutex;

    use super::{HttpError, HttpGet};

    /// Jawaban palsu berdasarkan potongan URL. Mencatat semua URL yang diminta.
    #[derive(Default)]
    pub struct FakeHttp {
        replies: Mutex<Vec<(String, Result<String, HttpError>)>>,
        pub requests: Mutex<Vec<String>>,
    }

    impl FakeHttp {
        pub fn reply(&self, url_part: &str, body: &str) {
            self.set(url_part, Ok(body.to_owned()));
        }

        pub fn fail(&self, url_part: &str, error: HttpError) {
            self.set(url_part, Err(error));
        }

        fn set(&self, url_part: &str, reply: Result<String, HttpError>) {
            let mut replies = self.replies.lock().unwrap();
            replies.retain(|(part, _)| part != url_part);
            replies.push((url_part.to_owned(), reply));
        }

        pub fn count(&self, url_part: &str) -> usize {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter(|u| u.contains(url_part))
                .count()
        }
    }

    impl HttpGet for FakeHttp {
        fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<String, HttpError> {
            self.requests.lock().unwrap().push(url.to_owned());
            self.replies
                .lock()
                .unwrap()
                .iter()
                .find(|(part, _)| url.contains(part.as_str()))
                .map(|(_, reply)| reply.clone())
                .unwrap_or(Err(HttpError::Status(404)))
        }
    }
}
