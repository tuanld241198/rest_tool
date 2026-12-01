//! `rt`: giao diện dòng lệnh của rest_tool. Output luôn là JSON để
//! người và máy (test, script, Claude) đều đọc được.

mod col;

use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use rest_tool_core::{Header, HttpClient, RequestSpec, parse_curl, to_curl};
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
    /// Chuyển request (JSON RequestSpec) thành lệnh curl: in {"curl": "..."}
    ToCurl {
        /// File JSON; bỏ trống hoặc "-" thì đọc từ stdin
        file: Option<String>,
    },
    /// Chuyển lệnh curl thành request: in {"request": {...}, "warnings": [...]}
    FromCurl {
        /// Lệnh curl; bỏ trống hoặc "-" thì đọc từ stdin
        command: Option<String>,
    },
    /// Thao tác collection (thư mục và request lưu trong một file JSON)
    Col {
        #[command(subcommand)]
        cmd: col::ColCmd,
    },
}

/// Đọc đối số, hoặc stdin khi đối số trống hay là "-".
fn arg_or_stdin(arg: Option<String>) -> Result<String> {
    match arg.as_deref() {
        None | Some("-") => {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).context("đọc stdin")?;
            Ok(s)
        }
        Some(v) => Ok(v.to_string()),
    }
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
                ..Default::default()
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
        Command::ToCurl { file } => {
            let raw = match file.as_deref() {
                None | Some("-") => arg_or_stdin(None)?,
                Some(path) => {
                    std::fs::read_to_string(path).with_context(|| format!("đọc file {path}"))?
                }
            };
            let spec: RequestSpec =
                serde_json::from_str(&raw).context("JSON không đúng dạng RequestSpec")?;
            println!("{}", json!({ "curl": to_curl(&spec) }));
            Ok(())
        }
        Command::FromCurl { command } => {
            let raw = arg_or_stdin(command)?;
            let parsed = parse_curl(&raw)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "request": parsed.spec,
                    "warnings": parsed.warnings,
                }))?
            );
            Ok(())
        }
        Command::Col { cmd } => col::run(cmd).await,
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
