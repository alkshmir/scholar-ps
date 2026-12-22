use std::time::Duration;

use ureq::Agent;

use crate::parser::{
    decode_windows_31j, encode_form_windows_31j, extract_bg2_options, extract_detail_target,
    extract_hidden_inputs, extract_login_tokens, extract_title, parse_repayment_info,
    parse_scholarship_number,
};
use crate::{Credentials, RepaymentInfo, ScraperError};

const BASE_URL: &str = "https://scholar-ps.sas.jasso.go.jp/mypage/";
const ORIGIN: &str = "https://scholar-ps.sas.jasso.go.jp";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Synchronously logs in to スカラネット・パーソナル and fetches 返還情報 from 詳細情報 tab.
pub fn fetch_repayment_info(credentials: &Credentials) -> Result<RepaymentInfo, ScraperError> {
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build();
    let agent: Agent = config.into();

    // Step 1: Initialize session cookies on top page
    let top_url = format!("{BASE_URL}top_open.do");
    let _ = get_html(&agent, &top_url, None)?;

    // Step 2: Open login page and extract Struts token
    let login_open_url = format!("{BASE_URL}login_open.do");
    let login_html = get_html(&agent, &login_open_url, Some(&top_url))?;
    let tokens = extract_login_tokens(&login_html)?;

    // Step 3: Submit user ID and password
    let login_submit_url = format!("{BASE_URL}login_submit.do");
    let login_params = [
        ("struts.token.name", tokens.token_name.as_str()),
        ("token", tokens.token.as_str()),
        ("failedCount", tokens.failed_count.as_str()),
        ("userId", credentials.user.as_str()),
        ("password", credentials.password.as_str()),
    ];
    let step3_html = post_form(&agent, &login_submit_url, &login_open_url, &login_params)?;
    if !step3_html.contains("syogkseiBgKakunin_submit") {
        return Err(ScraperError::UnexpectedPage {
            expected: "奨学生番号確認",
            title: extract_title(&step3_html),
        });
    }

    // Step 4: Submit scholarship number verification
    let valid_bg2 = extract_bg2_options(&step3_html)?;
    let (bg1, bg2, bg3) = parse_scholarship_number(&credentials.number, &valid_bg2)?;
    let mut owned_params = extract_hidden_inputs(&step3_html);
    owned_params.push(("syogkseiBg1".to_string(), bg1));
    owned_params.push(("syogkseiBg2".to_string(), bg2));
    owned_params.push(("syogkseiBg3".to_string(), bg3));
    let step4_params: Vec<(&str, &str)> = owned_params
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();

    let bg_submit_url = format!("{BASE_URL}syogkseiBgKakunin_submit.do");
    let overview_html = post_form(&agent, &bg_submit_url, &login_submit_url, &step4_params)?;
    if !overview_html.contains("syosaiJoho_open") {
        return Err(ScraperError::UnexpectedPage {
            expected: "全体概要",
            title: extract_title(&overview_html),
        });
    }

    // Step 5: Navigate to 詳細情報 tab for the matching scholarship number
    let detail_url = format!("{BASE_URL}syosaiJoho_open.do");
    let target = extract_detail_target(&overview_html, &credentials.number);
    let detail_params: Vec<(&str, &str)> = match target.as_deref() {
        Some(t) => vec![("taisyoSyogkseiBg", t)],
        None => Vec::new(),
    };
    let detail_html = post_form(&agent, &detail_url, &bg_submit_url, &detail_params)?;

    let result = parse_repayment_info(&detail_html);

    // Step 6: Best-effort logout to avoid leaving active sessions on the server
    let logout_url = format!("{BASE_URL}logout_open.do");
    let _ = post_form(&agent, &logout_url, &detail_url, &[]);

    result
}

fn get_html(agent: &Agent, url: &str, referer: Option<&str>) -> Result<String, ScraperError> {
    let mut req = agent
        .get(url)
        .header("Accept-Language", "ja,en-US;q=0.9,en;q=0.8");
    if let Some(r) = referer {
        req = req.header("Referer", r);
    }
    let resp = req.call().map_err(Box::new)?;
    let bytes = resp.into_body().read_to_vec().map_err(Box::new)?;
    Ok(decode_windows_31j(&bytes))
}

fn post_form(
    agent: &Agent,
    url: &str,
    referer: &str,
    params: &[(&str, &str)],
) -> Result<String, ScraperError> {
    let body = encode_form_windows_31j(params);
    let resp = agent
        .post(url)
        .header("Accept-Language", "ja,en-US;q=0.9,en;q=0.8")
        .header("Referer", referer)
        .header("Origin", ORIGIN)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body)
        .map_err(Box::new)?;
    let bytes = resp.into_body().read_to_vec().map_err(Box::new)?;
    Ok(decode_windows_31j(&bytes))
}
