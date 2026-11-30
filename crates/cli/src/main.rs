//! `rt`: giao diện dòng lệnh của rest_tool. Output luôn là JSON để
//! người và máy (test, script, Claude) đều đọc được.

use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use rest_tool_core::{Header, HttpClient, RequestSpec};
use serde_json::json;

#[derive(Parser)]
#[command(
    name = "rt",
    version,
    about = "Công cụ gửi request nhẹ, giống curl/Postman"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Gửi một HTTP request và in kết quả dạng JSON
    Send {
        url: String,
        /// Phương thức HTTP
        #[arg(short = 'X', long = "method", default_value = "GET")]
        method: String,
        /// Header dạng "Tên: giá trị", lặp lại được
        #[arg(short = 'H', long = "header")]
        headers: Vec<String>,
        /// Body của request
        #[arg(short = 'd', long = "data")]
        body: Option<String>,
        /// Thời gian chờ tối đa (ms)
        #[arg(long = "timeout")]
        timeout_ms: Option<u64>,
        /// Gửi N lần và chỉ in thống kê (dùng để đo hiệu năng/RAM)
        #[arg(long, default_value_t = 1)]
        repeat: u32,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tạo runtime");
    match rt.block_on(run(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            println!("{}", json!({ "error": format!("{e:#}") }));
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Send {
            url,
            method,
            headers,
            body,
            timeout_ms,
            repeat,
        } => {
            let headers = headers
                .iter()
                .map(|raw| Header::parse(raw).with_context(|| format!("header sai dạng: {raw}")))
                .collect::<Result<Vec<_>>>()?;
            let spec = RequestSpec {
                method,
                url,
                headers,
                body,
                timeout_ms,
            };
            let client = HttpClient::new()?;
            if repeat <= 1 {
                let resp = client.execute(&spec).await?;
                println!("{}", serde_json::to_string_pretty(&resp)?);
                Ok(())
            } else {
                send_repeated(&client, &spec, repeat).await
            }
        }
    }
}

async fn send_repeated(client: &HttpClient, spec: &RequestSpec, n: u32) -> Result<()> {
    let started = Instant::now();
    let (mut ok, mut failed, mut last_status) = (0u32, 0u32, None);
    for _ in 0..n {
        match client.execute(spec).await {
            Ok(resp) => {
                ok += 1;
                last_status = Some(resp.status);
            }
            Err(_) => failed += 1,
        }
    }
    let total_ms = started.elapsed().as_millis() as u64;
    println!(
        "{}",
        json!({
            "count": n,
            "ok": ok,
            "failed": failed,
            "last_status": last_status,
            "total_ms": total_ms,
            "avg_ms": total_ms as f64 / n as f64,
        })
    );
    if failed > 0 {
        bail!("{failed}/{n} request thất bại");
    }
    Ok(())
}
