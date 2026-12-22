use std::fmt::Write as _;

use encoding_rs::SHIFT_JIS;
use scraper::{ElementRef, Html, Selector};
use serde_json::{Map, Number, Value};

use crate::{RepaymentInfo, ScraperError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginFormTokens {
    pub token_name: String,
    pub token: String,
    pub failed_count: String,
}

/// Decodes Windows-31J (Shift_JIS) bytes returned by スカラネット・パーソナル.
pub fn decode_windows_31j(bytes: &[u8]) -> String {
    let (decoded, _, _) = SHIFT_JIS.decode(bytes);
    decoded.into_owned()
}

/// Encodes form key-value pairs as `application/x-www-form-urlencoded` using Windows-31J.
pub fn encode_form_windows_31j(params: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (i, (k, v)) in params.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        push_encoded_component(&mut out, k);
        out.push('=');
        push_encoded_component(&mut out, v);
    }
    out
}

fn push_encoded_component(out: &mut String, s: &str) {
    let (bytes, _, _) = SHIFT_JIS.encode(s);
    for &b in bytes.as_ref() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
}

pub fn extract_title(html: &str) -> String {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("title").expect("valid selector");
    doc.select(&sel)
        .next()
        .map(|el| normalize_text(&el.text().collect::<String>()))
        .unwrap_or_default()
}

pub fn extract_login_tokens(html: &str) -> Result<LoginFormTokens, ScraperError> {
    let doc = Html::parse_document(html);
    let token_name = select_input_value(&doc, r#"input[name="struts.token.name"]"#)
        .unwrap_or_else(|| "token".to_string());
    let token = select_input_value(&doc, r#"input[name="token"]"#)
        .ok_or(ScraperError::MissingFormField("token"))?;
    let failed_count =
        select_input_value(&doc, r#"input[name="failedCount"]"#).unwrap_or_else(|| "0".to_string());
    Ok(LoginFormTokens {
        token_name,
        token,
        failed_count,
    })
}

fn select_input_value(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).expect("valid selector");
    doc.select(&sel)
        .next()
        .and_then(|el| el.value().attr("value"))
        .map(ToOwned::to_owned)
}

pub fn extract_hidden_inputs(html: &str) -> Vec<(String, String)> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse(r#"input[type="hidden"]"#).expect("valid selector");
    doc.select(&sel)
        .filter_map(|el| {
            let name = el.value().attr("name")?.to_string();
            let value = el.value().attr("value").unwrap_or("").to_string();
            Some((name, value))
        })
        .collect()
}

pub fn extract_bg2_options(html: &str) -> Result<Vec<String>, ScraperError> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse(r#"select[name="syogkseiBg2"] option"#).expect("valid selector");
    let opts: Vec<String> = doc
        .select(&sel)
        .filter_map(|el| {
            let val = el.value().attr("value")?.trim();
            if val.is_empty() {
                None
            } else {
                Some(val.to_string())
            }
        })
        .collect();
    if opts.is_empty() {
        return Err(ScraperError::MissingFormField("syogkseiBg2"));
    }
    Ok(opts)
}

/// Splits a scholarship number (e.g. `123-01-456789` or `12301456789`) into `(bg1, bg2, bg3)`.
pub fn parse_scholarship_number(
    raw: &str,
    valid_bg2: &[String],
) -> Result<(String, String, String), ScraperError> {
    let trimmed = raw.trim();

    // Case 1: delimited by '-', whitespace, or '_'
    let parts: Vec<&str> = trimmed
        .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() == 3
        && (1..=3).contains(&parts[0].chars().count())
        && valid_bg2.iter().any(|opt| opt == parts[1])
        && (1..=6).contains(&parts[2].chars().count())
    {
        return Ok((
            parts[0].to_string(),
            parts[1].to_string(),
            parts[2].to_string(),
        ));
    }

    // Case 2: concatenated string (3-char bg1 + bg2 option + up to 6-char bg3)
    let compact: String = trimmed
        .chars()
        .filter(|c| *c != '-' && *c != '_' && !c.is_whitespace())
        .collect();
    let chars: Vec<char> = compact.chars().collect();

    let mut sorted_opts: Vec<&str> = valid_bg2.iter().map(String::as_str).collect();
    sorted_opts.sort_by_key(|s| std::cmp::Reverse(s.chars().count()));

    for opt in sorted_opts {
        let opt_chars: Vec<char> = opt.chars().collect();
        let min_len = 3 + opt_chars.len() + 1;
        let max_len = 3 + opt_chars.len() + 6;
        if chars.len() >= min_len && chars.len() <= max_len {
            let mid = &chars[3..3 + opt_chars.len()];
            if mid == opt_chars.as_slice() {
                let bg1: String = chars[..3].iter().collect();
                let bg3: String = chars[3 + opt_chars.len()..].iter().collect();
                return Ok((bg1, opt.to_string(), bg3));
            }
        }
    }

    Err(ScraperError::InvalidScholarshipNumber)
}

/// Extracts `taisyoSyogkseiBg` argument from `syosaiJoho_open` button on the overview page.
pub fn extract_detail_target(html: &str, raw_number: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse(r#"input[name="syosaiJoho_open"]"#).expect("valid selector");

    let normalized_target = compact_alnum(raw_number);
    let mut first_arg: Option<String> = None;

    for el in doc.select(&sel) {
        let onclick = match el.value().attr("onclick") {
            Some(s) => s,
            None => continue,
        };
        let arg = match extract_js_second_single_quoted_arg(onclick) {
            Some(s) => s,
            None => continue,
        };

        if let Some(val) = el.value().attr("value")
            && compact_alnum(val) == normalized_target
        {
            return Some(arg);
        }
        if first_arg.is_none() {
            first_arg = Some(arg);
        }
    }

    first_arg
}

fn compact_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '-' && *c != '_' && !c.is_whitespace())
        .collect()
}

fn extract_js_second_single_quoted_arg(onclick: &str) -> Option<String> {
    // Matches calls like `doSubmitKobetuAll(this, '60...', '', 2);`
    let open = onclick.find('(')?;
    let args = &onclick[open + 1..];
    let first_quote = args.find('\'')?;
    let rest = &args[first_quote + 1..];
    let second_quote = rest.find('\'')?;
    Some(rest[..second_quote].to_string())
}

/// Extracts the 返還情報 table from 詳細情報 HTML into a Japanese-keyed JSON map,
/// stripping units such as 円 and 回 from numeric values.
pub fn parse_repayment_info(html: &str) -> Result<RepaymentInfo, ScraperError> {
    let doc = Html::parse_document(html);
    let row_sel = Selector::parse("tr.henkan-joho-row").expect("valid selector");
    let th_sel = Selector::parse("th").expect("valid selector");
    let td_sel = Selector::parse("td").expect("valid selector");

    let mut map = Map::new();

    // Primary strategy: dedicated `tr.henkan-joho-row` rows
    for row in doc.select(&row_sel) {
        insert_row_pair(&mut map, row, &th_sel, &td_sel);
    }

    // Fallback strategy: find innermost table whose header contains 返還情報
    if map.is_empty() {
        let table_sel = Selector::parse("table").expect("valid selector");
        let tr_sel = Selector::parse("tr").expect("valid selector");
        let tables: Vec<ElementRef<'_>> = doc.select(&table_sel).collect();
        for table in tables.into_iter().rev() {
            let has_header = table.select(&th_sel).any(|th| {
                let text = normalize_text(&th.text().collect::<String>());
                text == "返還情報"
            });
            let has_nested_table = table.select(&table_sel).count() > 1;
            if has_header && !has_nested_table {
                for row in table.select(&tr_sel) {
                    insert_row_pair(&mut map, row, &th_sel, &td_sel);
                }
                break;
            }
        }
    }

    if map.is_empty() {
        return Err(ScraperError::RepaymentTableNotFound);
    }

    Ok(RepaymentInfo(map))
}

fn insert_row_pair(
    map: &mut Map<String, Value>,
    row: ElementRef<'_>,
    th_sel: &Selector,
    td_sel: &Selector,
) {
    let (Some(th), Some(td)) = (row.select(th_sel).next(), row.select(td_sel).next()) else {
        return;
    };
    let key = normalize_text(&th.text().collect::<String>());
    if key.is_empty() || key == "返還情報" {
        return;
    }
    let raw_val = normalize_text(&td.text().collect::<String>());
    map.insert(key, parse_cell_value(&raw_val));
}

fn normalize_text(s: &str) -> String {
    let cleaned = s.replace(['\u{00A0}', '\u{3000}'], " ");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Converts a cell value to a JSON number when it ends with a unit like 円, 回, or %,
/// stripping commas and the unit suffix; otherwise preserves it as a JSON string.
pub fn parse_cell_value(raw: &str) -> Value {
    let s = normalize_text(raw);

    for suffix in ["円", "回"] {
        if let Some(num_part) = s.strip_suffix(suffix) {
            let digits = num_part.trim().replace(',', "");
            if let Ok(n) = digits.parse::<i64>() {
                return Value::Number(Number::from(n));
            }
        }
    }

    for suffix in ["%", "％"] {
        if let Some(num_part) = s.strip_suffix(suffix) {
            let cleaned = num_part.trim().replace(',', "");
            if let Ok(n) = cleaned.parse::<i64>() {
                return Value::Number(Number::from(n));
            }
            if let Ok(f) = cleaned.parse::<f64>()
                && let Some(num) = Number::from_f64(f)
            {
                return Value::Number(num);
            }
        }
    }

    Value::String(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodes_shift_jis_form_values() {
        let encoded = encode_form_windows_31j(&[
            ("syogkseiBg1", "123"),
            ("syogkseiBg2", "ア"),
            ("syogkseiBg3", "456789"),
        ]);
        // 'ア' in Shift_JIS is 0x83 0x41
        assert_eq!(
            encoded,
            "syogkseiBg1=123&syogkseiBg2=%83A&syogkseiBg3=456789"
        );
    }

    #[test]
    fn parses_delimited_and_compact_scholarship_numbers() {
        let valid: Vec<String> = ["01", "02", "ア", "カタ"]
            .into_iter()
            .map(String::from)
            .collect();

        assert_eq!(
            parse_scholarship_number("123-01-456789", &valid).unwrap(),
            ("123".into(), "01".into(), "456789".into())
        );
        assert_eq!(
            parse_scholarship_number("12301456789", &valid).unwrap(),
            ("123".into(), "01".into(), "456789".into())
        );
        assert_eq!(
            parse_scholarship_number("123カタ456789", &valid).unwrap(),
            ("123".into(), "カタ".into(), "456789".into())
        );
        assert!(parse_scholarship_number("invalid", &valid).is_err());
    }

    #[test]
    fn extracts_login_tokens_from_html() {
        let html = r#"
        <html><head><title>ログイン - スカラネット・パーソナル</title></head><body>
        <form id="login_open" method="post">
            <input type="hidden" name="struts.token.name" value="token" />
            <input type="hidden" name="token" value="ABC123TOKEN" />
            <input type="hidden" name="failedCount" value="0" />
        </form></body></html>
        "#;
        let tokens = extract_login_tokens(html).unwrap();
        assert_eq!(tokens.token_name, "token");
        assert_eq!(tokens.token, "ABC123TOKEN");
        assert_eq!(tokens.failed_count, "0");
    }

    #[test]
    fn extracts_matching_detail_target() {
        let html = r#"
        <form id="zentaiGaiyo_open">
            <input type="button" name="syosaiJoho_open" value="111-01-000001"
                onclick="doSubmitKobetuAll(this, '6011101000001', '', 2);">
            <input type="button" name="syosaiJoho_open" value="222-02-000002"
                onclick="doSubmitKobetuAll(this, '6022202000002', '', 2);">
        </form>
        "#;
        assert_eq!(
            extract_detail_target(html, "22202000002").as_deref(),
            Some("6022202000002")
        );
        assert_eq!(
            extract_detail_target(html, "999-09-999999").as_deref(),
            Some("6011101000001")
        );
    }

    #[test]
    fn parses_repayment_info_and_strips_units() {
        let html = r#"
        <table class="border-none">
          <tbody>
            <tr>
              <td>
                <table class="content-large-main-syosaiJoho-bgColor border-none">
                  <tbody>
                    <tr>
                      <th colspan="3">&nbsp;返還情報</th>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">奨学生番号</th>
                      <td>123-01-456789</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">状態</th>
                      <td>
                        返還
                      </td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">学校名</th>
                      <td>テスト大学</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">貸与終了年月</th>
                      <td>2022年03月</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">貸与総額</th>
                      <td>2,112,000円</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">月賦返還回数</th>
                      <td>168回</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">月賦返還額</th>
                      <td>12,571円</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">利率</th>
                      <td>0.5%</td>
                    </tr>
                    <tr class="henkan-joho-row">
                      <th colspan="2">個人信用機関加入同意</th>
                      <td>有</td>
                    </tr>
                  </tbody>
                </table>
              </td>
            </tr>
          </tbody>
        </table>
        "#;

        let info = parse_repayment_info(html).unwrap();
        let val = serde_json::to_value(&info).unwrap();
        assert_eq!(
            val,
            json!({
                "奨学生番号": "123-01-456789",
                "状態": "返還",
                "学校名": "テスト大学",
                "貸与終了年月": "2022年03月",
                "貸与総額": 2112000,
                "月賦返還回数": 168,
                "月賦返還額": 12571,
                "利率": 0.5,
                "個人信用機関加入同意": "有"
            })
        );

        // Verify Japanese key order is preserved
        let keys: Vec<&String> = info.0.keys().collect();
        assert_eq!(keys[0], "奨学生番号");
        assert_eq!(keys[1], "状態");
        assert_eq!(keys[4], "貸与総額");
    }

    #[test]
    fn parses_repayment_info_via_fallback_without_row_class() {
        let html = r#"
        <table>
          <tbody>
            <tr><th colspan="3">&nbsp;返還情報</th></tr>
            <tr><th>返還総額(元金)</th><td>1,000,000円</td></tr>
            <tr><th>月賦返還残回数</th><td>10回</td></tr>
          </tbody>
        </table>
        "#;
        let info = parse_repayment_info(html).unwrap();
        assert_eq!(info.0.get("返還総額(元金)"), Some(&json!(1000000)));
        assert_eq!(info.0.get("月賦返還残回数"), Some(&json!(10)));
    }
}
