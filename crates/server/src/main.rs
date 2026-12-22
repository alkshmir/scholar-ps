use std::env;
use std::process::ExitCode;

use scholar_ps_scraper::{Credentials, RepaymentInfo, ScraperError, fetch_repayment_info};
use serde_json::json;
use tiny_http::{Header, Method, Response, Server, StatusCode};

fn main() -> ExitCode {
    let credentials = match Credentials::from_env() {
        Ok(c) => c,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let addr = listen_addr();
    let server = match Server::http(&addr) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("error: failed to bind HTTP server on {addr}: {err}");
            return ExitCode::FAILURE;
        }
    };

    eprintln!("listening on http://{addr}");

    for request in server.incoming_requests() {
        let method = request.method().clone();
        let path = request_path(request.url());

        let (status, body) = handle_route(&method, path, || fetch_repayment_info(&credentials));
        let response = json_response(status, body);
        if let Err(err) = request.respond(response) {
            eprintln!("error: failed to send HTTP response: {err}");
        }
    }

    ExitCode::SUCCESS
}

fn listen_addr() -> String {
    if let Ok(addr) = env::var("LISTEN_ADDR")
        && !addr.trim().is_empty()
    {
        return addr;
    }
    let port = env::var("PORT")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| "8080".to_string());
    format!("0.0.0.0:{port}")
}

fn request_path(url: &str) -> &str {
    url.split('?').next().unwrap_or("/")
}

fn handle_route<F>(method: &Method, path: &str, fetcher: F) -> (u16, String)
where
    F: FnOnce() -> Result<RepaymentInfo, ScraperError>,
{
    if *method != Method::Get {
        return (405, json!({ "error": "method not allowed" }).to_string());
    }

    match path {
        "/healthz" => (200, json!({ "status": "ok" }).to_string()),
        "/" => match fetcher() {
            Ok(info) => match serde_json::to_string(&info) {
                Ok(body) => (200, body),
                Err(err) => (500, json!({ "error": err.to_string() }).to_string()),
            },
            Err(err) => (502, json!({ "error": err.to_string() }).to_string()),
        },
        _ => (404, json!({ "error": "not found" }).to_string()),
    }
}

fn json_response(status: u16, body: String) -> Response<std::io::Cursor<Vec<u8>>> {
    let header = Header::from_bytes("Content-Type", "application/json; charset=utf-8")
        .expect("valid header");
    Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Map, Value};

    #[test]
    fn route_returns_healthz() {
        let (status, body) = handle_route(&Method::Get, "/healthz", || unreachable!());
        assert_eq!(status, 200);
        assert_eq!(body, r#"{"status":"ok"}"#);
    }

    #[test]
    fn route_returns_japanese_json_on_root() {
        let (status, body) = handle_route(&Method::Get, "/", || {
            let mut map = Map::new();
            map.insert("状態".to_string(), Value::String("返還".to_string()));
            map.insert("貸与総額".to_string(), json!(2112000));
            Ok(RepaymentInfo(map))
        });
        assert_eq!(status, 200);
        assert_eq!(body, r#"{"状態":"返還","貸与総額":2112000}"#);
    }

    #[test]
    fn route_rejects_non_get_and_unknown_path() {
        let (status, _) = handle_route(&Method::Post, "/", || unreachable!());
        assert_eq!(status, 405);

        let (status, _) = handle_route(&Method::Get, "/unknown", || unreachable!());
        assert_eq!(status, 404);
    }

    #[test]
    fn route_returns_502_on_scraper_error() {
        let (status, body) = handle_route(&Method::Get, "/", || {
            Err(ScraperError::RepaymentTableNotFound)
        });
        assert_eq!(status, 502);
        assert!(body.contains("error"));
    }
}
