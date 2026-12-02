//! `rt col ...`: thao tác collection (task 003). Đường dẫn trong collection dùng `/`,
//! ví dụ `Users/Admin/List`; `/` là thư mục gốc.

use std::path::Path;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use rest_tool_core::env::{self, Variable};
use rest_tool_core::exchange::{self, Format};
use rest_tool_core::{Collection, HttpClient, Item, RequestSpec, parse_curl, to_curl};
use serde_json::{Value, json};

#[derive(Subcommand)]
pub enum ColCmd {
    /// Tạo file collection rỗng (không ghi đè file đã có)
    New {
        file: String,
        #[arg(long, default_value = "Collection")]
        name: String,
    },
    /// In cây thư mục và request
    Ls { file: String },
    /// Tạo thư mục (tạo luôn các thư mục cha còn thiếu)
    Mkdir { file: String, path: String },
    /// Thêm request tại đường dẫn `thư/mục/Tên`, từ lệnh curl hoặc JSON RequestSpec
    Add {
        file: String,
        path: String,
        /// Lệnh curl
        #[arg(long, conflicts_with = "spec", required_unless_present = "spec")]
        curl: Option<String>,
        /// JSON RequestSpec; "-" để đọc từ stdin
        #[arg(long)]
        spec: Option<String>,
    },
    /// Xoá thư mục (kèm bên trong) hoặc request
    Rm { file: String, path: String },
    /// Chuyển item vào thư mục `dest` ("/" là gốc), tuỳ chọn vị trí
    Mv {
        file: String,
        path: String,
        dest: String,
        #[arg(long)]
        index: Option<usize>,
    },
    /// Đổi tên item
    Rename {
        file: String,
        path: String,
        new_name: String,
    },
    /// In request và lệnh curl tương ứng
    Show { file: String, path: String },
    /// Gửi request trong collection. `{{biến}}` lấy từ môi trường đang dùng (hoặc `--env`);
    /// thiếu biến thì báo lỗi, không gửi.
    Run {
        file: String,
        path: String,
        /// Dùng môi trường này thay cho môi trường đang chọn trong file
        #[arg(long)]
        env: Option<String>,
        /// Đặt/ghi đè biến cho lần chạy này: `tên=giá trị`, lặp lại được
        #[arg(long = "var")]
        vars: Vec<String>,
    },
    /// Xuất collection ra file định dạng json / xml / postman (ghi đè file đích)
    Export {
        file: String,
        out: String,
        #[arg(long, default_value = "json", value_parser = parse_export_format)]
        format: Format,
    },
    /// Nhập file json / xml / postman / yaak. File collection chưa có thì tạo mới từ file nhập;
    /// đã có thì thêm thành một thư mục mới (trong `--into`, mặc định gốc)
    Import {
        file: String,
        src: String,
        /// Bỏ trống để tự nhận diện
        #[arg(long, value_parser = parse_format)]
        format: Option<Format>,
        /// Thư mục đích trong collection, ví dụ `Users/Admin`
        #[arg(long)]
        into: Option<String>,
    },
    /// Cấu hình môi trường và biến (`{{tên}}`)
    Env {
        #[command(subcommand)]
        cmd: EnvCmd,
    },
}

#[derive(Subcommand)]
pub enum EnvCmd {
    /// In các môi trường, biến và môi trường đang dùng
    Ls { file: String },
    /// Tạo môi trường mới
    Add { file: String, name: String },
    /// Xoá môi trường
    Rm { file: String, name: String },
    /// Đặt giá trị biến trong môi trường (chưa có thì thêm)
    Set {
        file: String,
        env: String,
        name: String,
        value: String,
    },
    /// Xoá biến khỏi môi trường
    Unset {
        file: String,
        env: String,
        name: String,
    },
    /// Chọn môi trường đang dùng; bỏ trống tên để không dùng môi trường nào
    Use { file: String, name: Option<String> },
}

fn parse_format(raw: &str) -> Result<Format, String> {
    Format::parse(raw)
        .ok_or_else(|| format!("định dạng '{raw}' không hỗ trợ (json, xml, postman, yaak)"))
}

fn parse_export_format(raw: &str) -> Result<Format, String> {
    let f = parse_format(raw)?;
    if !f.can_export() {
        return Err(format!(
            "định dạng '{raw}' chỉ nhập được, không xuất được (json, xml, postman)"
        ));
    }
    Ok(f)
}

fn parse_var(raw: &str) -> Result<Variable> {
    let (name, value) = raw
        .split_once('=')
        .with_context(|| format!("--var cần dạng tên=giá trị: {raw}"))?;
    let name = name.trim();
    if name.is_empty() {
        bail!("--var thiếu tên biến: {raw}");
    }
    Ok(Variable::new(name, value))
}

fn run_env(cmd: EnvCmd) -> Result<Value> {
    Ok(match cmd {
        EnvCmd::Ls { file } => {
            let col = load(&file)?;
            json!({ "active": col.active_env, "environments": col.environments })
        }
        EnvCmd::Add { file, name } => {
            let mut col = load(&file)?;
            col.add_environment(&name)?;
            save(&col, &file)?;
            json!({ "added": name.trim() })
        }
        EnvCmd::Rm { file, name } => {
            let mut col = load(&file)?;
            col.remove_environment(&name)?;
            save(&col, &file)?;
            json!({ "removed": name, "active": col.active_env })
        }
        EnvCmd::Set {
            file,
            env,
            name,
            value,
        } => {
            let name = name.trim();
            if name.is_empty() {
                bail!("tên biến trống");
            }
            let mut col = load(&file)?;
            let e = col.environment_mut(&env)?;
            e.set(name, value);
            let out = json!({ "env": e.name, "variables": e.variables });
            save(&col, &file)?;
            out
        }
        EnvCmd::Unset { file, env, name } => {
            let mut col = load(&file)?;
            if !col.environment_mut(&env)?.unset(&name) {
                bail!("môi trường '{env}' không có biến '{name}'");
            }
            save(&col, &file)?;
            json!({ "env": env, "removed": name })
        }
        EnvCmd::Use { file, name } => {
            let mut col = load(&file)?;
            col.set_active_env(name.as_deref())?;
            save(&col, &file)?;
            json!({ "active": col.active_env })
        }
    })
}

fn split_path(p: &str) -> Vec<&str> {
    p.split('/').filter(|s| !s.is_empty()).collect()
}

fn load(file: &str) -> Result<Collection> {
    Ok(Collection::load(Path::new(file))?)
}

fn save(col: &Collection, file: &str) -> Result<()> {
    Ok(col.save(Path::new(file))?)
}

fn resolve(col: &Collection, path: &str) -> Result<u64> {
    let parts = split_path(path);
    col.find_by_path(&parts)
        .with_context(|| format!("không tìm thấy '{path}' trong collection"))
}

fn tree(items: &[Item]) -> Vec<Value> {
    items
        .iter()
        .map(|item| match item {
            Item::Folder(f) => json!({
                "type": "folder", "id": f.id, "name": f.name, "items": tree(&f.items),
            }),
            Item::Request(r) => json!({
                "type": "request", "id": r.id, "name": r.name,
                "method": r.spec.method, "url": r.spec.url,
            }),
        })
        .collect()
}

pub async fn run(cmd: ColCmd) -> Result<()> {
    let out = match cmd {
        ColCmd::New { file, name } => {
            if Path::new(&file).exists() {
                bail!("file {file} đã tồn tại, không ghi đè");
            }
            save(&Collection::new(name), &file)?;
            json!({ "created": file })
        }
        ColCmd::Ls { file } => {
            let col = load(&file)?;
            json!({
                "name": col.name,
                "requests": col.request_count(),
                "items": tree(&col.items),
            })
        }
        ColCmd::Mkdir { file, path } => {
            let mut col = load(&file)?;
            let parts = split_path(&path);
            if parts.is_empty() {
                bail!("đường dẫn thư mục trống");
            }
            let id = col.ensure_folder_path(&parts)?;
            save(&col, &file)?;
            json!({ "id": id })
        }
        ColCmd::Add {
            file,
            path,
            curl,
            spec,
        } => {
            let mut col = load(&file)?;
            let parts = split_path(&path);
            let Some((name, parents)) = parts.split_last() else {
                bail!("cần đường dẫn dạng thư/mục/Tên");
            };
            let (spec, warnings) = match (curl, spec) {
                (Some(c), _) => {
                    let parsed = parse_curl(&c)?;
                    (parsed.spec, parsed.warnings)
                }
                (None, Some(s)) => {
                    let raw = crate::arg_or_stdin(Some(s))?;
                    let spec: RequestSpec =
                        serde_json::from_str(&raw).context("JSON không đúng dạng RequestSpec")?;
                    (spec, Vec::new())
                }
                (None, None) => bail!("cần --curl hoặc --spec"),
            };
            let parent = col.ensure_folder_path(parents)?;
            let id = col.add_request(parent, *name, spec)?;
            save(&col, &file)?;
            json!({ "id": id, "path": col.path_of(id), "warnings": warnings })
        }
        ColCmd::Rm { file, path } => {
            let mut col = load(&file)?;
            let id = resolve(&col, &path)?;
            let removed = col.remove(id)?;
            save(&col, &file)?;
            json!({ "removed": removed.name() })
        }
        ColCmd::Mv {
            file,
            path,
            dest,
            index,
        } => {
            let mut col = load(&file)?;
            let id = resolve(&col, &path)?;
            let target = if split_path(&dest).is_empty() {
                None
            } else {
                Some(resolve(&col, &dest)?)
            };
            col.move_item(id, target, index)?;
            save(&col, &file)?;
            json!({ "id": id, "path": col.path_of(id) })
        }
        ColCmd::Rename {
            file,
            path,
            new_name,
        } => {
            let mut col = load(&file)?;
            let id = resolve(&col, &path)?;
            col.rename(id, new_name)?;
            save(&col, &file)?;
            json!({ "id": id, "path": col.path_of(id) })
        }
        ColCmd::Show { file, path } => {
            let col = load(&file)?;
            let id = resolve(&col, &path)?;
            let r = col
                .request(id)
                .with_context(|| format!("'{path}' là thư mục, không phải request"))?;
            json!({ "id": r.id, "name": r.name, "request": r.spec, "curl": to_curl(&r.spec) })
        }
        ColCmd::Run {
            file,
            path,
            env: env_name,
            vars,
        } => {
            let col = load(&file)?;
            let id = resolve(&col, &path)?;
            let r = col
                .request(id)
                .with_context(|| format!("'{path}' là thư mục, không phải request"))?;
            let base = match &env_name {
                Some(n) => {
                    &col.environment(n)
                        .with_context(|| format!("không có môi trường '{n}'"))?
                        .variables
                }
                None => col.variables(),
            };
            // Biến --var đứng trước nên thắng biến cùng tên của môi trường.
            let mut all = vars
                .iter()
                .map(|v| parse_var(v))
                .collect::<Result<Vec<_>>>()?;
            all.extend(base.iter().cloned());
            let (spec, missing) = env::resolve(r.spec.clone(), &all);
            if !missing.is_empty() {
                bail!(
                    "thiếu biến: {} (môi trường: {})",
                    missing.join(", "),
                    env_name
                        .as_deref()
                        .or(col.active_env.as_deref())
                        .unwrap_or("không có")
                );
            }
            let resp = HttpClient::new()?.execute(&spec).await?;
            serde_json::to_value(resp)?
        }
        ColCmd::Export { file, out, format } => {
            let col = load(&file)?;
            let warnings = exchange::export_to_file(&col, format, Path::new(&out))?;
            json!({ "exported": out, "format": format.name(), "warnings": warnings })
        }
        ColCmd::Import {
            file,
            src,
            format,
            into,
        } => {
            let imported = exchange::import_file(Path::new(&src), format)?;
            let name = imported.collection.name.clone();
            let requests = imported.collection.request_count();
            if Path::new(&file).exists() {
                let mut col = load(&file)?;
                let parent = match into.as_deref().map(split_path) {
                    Some(parts) if !parts.is_empty() => col.ensure_folder_path(&parts)?,
                    _ => None,
                };
                let id = col.merge(imported.collection, parent)?;
                save(&col, &file)?;
                json!({
                    "imported": name, "requests": requests, "id": id,
                    "path": col.path_of(id), "warnings": imported.warnings,
                })
            } else {
                if into.is_some() {
                    bail!("--into chỉ dùng khi file collection đã có");
                }
                save(&imported.collection, &file)?;
                json!({
                    "imported": name, "requests": requests, "created": file,
                    "warnings": imported.warnings,
                })
            }
        }
        ColCmd::Env { cmd } => run_env(cmd)?,
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
