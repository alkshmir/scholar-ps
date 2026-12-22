mod client;
pub mod parser;

use std::env;
use std::fmt;

use serde::Serialize;
use thiserror::Error;

pub use client::fetch_repayment_info;

/// Credentials loaded from environment variables for スカラネット・パーソナル.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub user: String,
    pub password: String,
    pub number: String,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("user", &"[REDACTED]")
            .field("password", &"[REDACTED]")
            .field("number", &"[REDACTED]")
            .finish()
    }
}

impl Credentials {
    pub fn from_env() -> Result<Self, ScraperError> {
        let user = read_required_env("SCHOLAR_PS_USER")?;
        let password = read_required_env("SCHOLAR_PS_PASSWORD")?;
        let number = read_required_env("SCHOLAR_PS_NUMBER")?;
        Ok(Self {
            user,
            password,
            number,
        })
    }
}

fn read_required_env(name: &'static str) -> Result<String, ScraperError> {
    match env::var(name) {
        Ok(val) if !val.trim().is_empty() => Ok(val),
        _ => Err(ScraperError::MissingEnvVar(name)),
    }
}

/// Key-value map representing the 返還情報 table in original display order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RepaymentInfo(pub serde_json::Map<String, serde_json::Value>);

#[derive(Debug, Error)]
pub enum ScraperError {
    #[error("required environment variable `{0}` is not set or empty")]
    MissingEnvVar(&'static str),

    #[error("HTTP request failed: {0}")]
    Http(#[from] Box<ureq::Error>),

    #[error("failed to read HTTP response body: {0}")]
    Io(#[from] std::io::Error),

    #[error("missing expected form field `{0}` in response HTML")]
    MissingFormField(&'static str),

    #[error("invalid SCHOLAR_PS_NUMBER format")]
    InvalidScholarshipNumber,

    #[error("unexpected page (expected {expected}, got title `{title}`)")]
    UnexpectedPage {
        expected: &'static str,
        title: String,
    },

    #[error("repayment information table (返還情報) was not found in detail page")]
    RepaymentTableNotFound,
}
