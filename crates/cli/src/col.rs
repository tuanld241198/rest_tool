//! `rt col ...`: thao tác collection (task 003). Đường dẫn trong collection dùng `/`,
//! ví dụ `Users/Admin/List`; `/` là thư mục gốc.

use std::path::Path;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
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
    /// Gửi request trong collection
    Run { file: String, path: String },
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
        ColCmd::Run { file, path } => {
            let col = load(&file)?;
            let id = resolve(&col, &path)?;
            let r = col
                .request(id)
                .with_context(|| format!("'{path}' là thư mục, không phải request"))?;
            let resp = HttpClient::new()?.execute(&r.spec).await?;
            serde_json::to_value(resp)?
        }
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
