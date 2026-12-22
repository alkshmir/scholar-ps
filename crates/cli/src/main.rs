use std::process::ExitCode;

use scholar_ps_scraper::{Credentials, fetch_repayment_info};

fn main() -> ExitCode {
    match run() {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, Box<dyn std::error::Error>> {
    let credentials = Credentials::from_env()?;
    let info = fetch_repayment_info(&credentials)?;
    let json = serde_json::to_string_pretty(&info)?;
    Ok(json)
}
