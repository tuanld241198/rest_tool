//! Collection: cây thư mục chứa request, lưu trong một file JSON (ADR 0003).
//!
//! Mọi thao tác dùng `ItemId`. Id được lưu trong file và duy nhất trong một collection.
//! Không giữ chỉ mục phụ trong RAM: tìm kiếm duyệt cây trực tiếp (collection cỡ vài nghìn
//! request thì vẫn rất nhanh, và tốn ít bộ nhớ hơn).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::env::{self, Environment, Missing, Variable};
use crate::model::RequestSpec;

/// Phiên bản định dạng file hiện tại.
pub const FORMAT_VERSION: u32 = 1;

pub type ItemId = u64;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CollectionError {
    #[error("không tìm thấy item {0}")]
    NotFound(ItemId),
    #[error("item {0} không phải thư mục")]
    NotAFolder(ItemId),
    #[error("không thể chuyển thư mục vào chính nó hoặc thư mục con của nó")]
    MoveIntoItself,
    #[error("phiên bản file {0} không được hỗ trợ (hỗ trợ: {FORMAT_VERSION})")]
    UnsupportedVersion(u32),
    #[error("id {0} bị trùng trong file")]
    DuplicateId(ItemId),
    #[error("file collection không hợp lệ: {0}")]
    Parse(String),
    #[error("lỗi đọc/ghi file: {0}")]
    Io(String),
    #[error("môi trường '{0}' đã có")]
    EnvExists(String),
    #[error("không có môi trường '{0}'")]
    EnvNotFound(String),
    #[error("tên môi trường trống")]
    EnvNameEmpty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub version: u32,
    pub name: String,
    /// Các môi trường (task 007). Không ghi ra file khi rỗng nên file cũ không đổi.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub environments: Vec<Environment>,
    /// Tên môi trường đang dùng khi gửi request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_env: Option<String>,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    Folder(Folder),
    Request(SavedRequest),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: ItemId,
    pub name: String,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRequest {
    pub id: ItemId,
    pub name: String,
    #[serde(flatten)]
    pub spec: RequestSpec,
}

impl Item {
    pub fn id(&self) -> ItemId {
        match self {
            Item::Folder(f) => f.id,
            Item::Request(r) => r.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Item::Folder(f) => &f.name,
            Item::Request(r) => &r.name,
        }
    }

    fn set_name(&mut self, name: String) {
        match self {
            Item::Folder(f) => f.name = name,
            Item::Request(r) => r.name = name,
        }
    }

    fn children(&self) -> &[Item] {
        match self {
            Item::Folder(f) => &f.items,
            Item::Request(_) => &[],
        }
    }
}

impl Collection {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            version: FORMAT_VERSION,
            name: name.into(),
            environments: Vec::new(),
            active_env: None,
            items: Vec::new(),
        }
    }

    // --- Môi trường ------------------------------------------------------------

    pub fn environment(&self, name: &str) -> Option<&Environment> {
        self.environments.iter().find(|e| e.name == name)
    }

    pub fn environment_mut(&mut self, name: &str) -> Result<&mut Environment, CollectionError> {
        self.environments
            .iter_mut()
            .find(|e| e.name == name)
            .ok_or_else(|| CollectionError::EnvNotFound(name.to_string()))
    }

    /// Môi trường đang dùng (None nếu chưa chọn hoặc tên không còn tồn tại).
    pub fn active_environment(&self) -> Option<&Environment> {
        self.environment(self.active_env.as_deref()?)
    }

    /// Biến của môi trường đang dùng (rỗng nếu chưa chọn).
    pub fn variables(&self) -> &[Variable] {
        self.active_environment()
            .map_or(&[], |e| e.variables.as_slice())
    }

    pub fn add_environment(&mut self, name: &str) -> Result<(), CollectionError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CollectionError::EnvNameEmpty);
        }
        if self.environment(name).is_some() {
            return Err(CollectionError::EnvExists(name.to_string()));
        }
        self.environments.push(Environment::new(name));
        Ok(())
    }

    /// Xoá môi trường; nếu đang dùng thì bỏ chọn.
    pub fn remove_environment(&mut self, name: &str) -> Result<Environment, CollectionError> {
        let i = self
            .environments
            .iter()
            .position(|e| e.name == name)
            .ok_or_else(|| CollectionError::EnvNotFound(name.to_string()))?;
        if self.active_env.as_deref() == Some(name) {
            self.active_env = None;
        }
        Ok(self.environments.remove(i))
    }

    /// Chọn môi trường đang dùng; `None` = không dùng môi trường nào.
    pub fn set_active_env(&mut self, name: Option<&str>) -> Result<(), CollectionError> {
        if let Some(n) = name
            && self.environment(n).is_none()
        {
            return Err(CollectionError::EnvNotFound(n.to_string()));
        }
        self.active_env = name.map(str::to_string);
        Ok(())
    }

    /// Thay `{{biến}}` trong request bằng biến của môi trường đang dùng.
    pub fn resolve(&self, spec: RequestSpec) -> (RequestSpec, Missing) {
        env::resolve(spec, self.variables())
    }

    // --- Tra cứu ---------------------------------------------------------------

    pub fn get(&self, id: ItemId) -> Option<&Item> {
        find(&self.items, id)
    }

    pub fn get_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        find_mut(&mut self.items, id)
    }

    pub fn request(&self, id: ItemId) -> Option<&SavedRequest> {
        match self.get(id) {
            Some(Item::Request(r)) => Some(r),
            _ => None,
        }
    }

    pub fn request_mut(&mut self, id: ItemId) -> Option<&mut SavedRequest> {
        match self.get_mut(id) {
            Some(Item::Request(r)) => Some(r),
            _ => None,
        }
    }

    /// Thư mục cha (None = gốc) và vị trí của item.
    pub fn locate(&self, id: ItemId) -> Option<(Option<ItemId>, usize)> {
        locate(&self.items, None, id)
    }

    /// Đường dẫn tên từ gốc tới item, ví dụ `["Users", "List"]`.
    pub fn path_of(&self, id: ItemId) -> Option<Vec<String>> {
        let mut path = Vec::new();
        path_of(&self.items, id, &mut path).then_some(path)
    }

    /// Tìm item theo đường dẫn tên; tên trùng thì lấy item đầu tiên.
    pub fn find_by_path<S: AsRef<str>>(&self, path: &[S]) -> Option<ItemId> {
        let (last, parents) = path.split_last()?;
        let mut items = &self.items;
        for name in parents {
            match items
                .iter()
                .find(|i| matches!(i, Item::Folder(_)) && i.name() == name.as_ref())
            {
                Some(Item::Folder(f)) => items = &f.items,
                _ => return None,
            }
        }
        items
            .iter()
            .find(|i| i.name() == last.as_ref())
            .map(Item::id)
    }

    /// Duyệt cây theo thứ tự hiển thị, kèm độ sâu.
    pub fn walk(&self, mut visit: impl FnMut(usize, &Item)) {
        fn go(items: &[Item], depth: usize, visit: &mut dyn FnMut(usize, &Item)) {
            for item in items {
                visit(depth, item);
                go(item.children(), depth + 1, visit);
            }
        }
        go(&self.items, 0, &mut visit);
    }

    pub fn request_count(&self) -> usize {
        let mut n = 0;
        self.walk(|_, i| n += usize::from(matches!(i, Item::Request(_))));
        n
    }

    // --- Thay đổi ----------------------------------------------------------------

    pub fn add_folder(
        &mut self,
        parent: Option<ItemId>,
        name: impl Into<String>,
    ) -> Result<ItemId, CollectionError> {
        let id = self.next_id();
        self.container_mut(parent)?.push(Item::Folder(Folder {
            id,
            name: name.into(),
            items: Vec::new(),
        }));
        Ok(id)
    }

    pub fn add_request(
        &mut self,
        parent: Option<ItemId>,
        name: impl Into<String>,
        spec: RequestSpec,
    ) -> Result<ItemId, CollectionError> {
        let id = self.next_id();
        self.container_mut(parent)?
            .push(Item::Request(SavedRequest {
                id,
                name: name.into(),
                spec,
            }));
        Ok(id)
    }

    /// Lấy thư mục theo đường dẫn tên, tạo những thư mục còn thiếu (giống `mkdir -p`).
    pub fn ensure_folder_path<S: AsRef<str>>(
        &mut self,
        path: &[S],
    ) -> Result<Option<ItemId>, CollectionError> {
        let mut parent = None;
        for (depth, name) in path.iter().enumerate() {
            let existing = self.find_by_path(&path[..=depth]);
            parent = match existing {
                Some(id) if matches!(self.get(id), Some(Item::Folder(_))) => Some(id),
                Some(id) => return Err(CollectionError::NotAFolder(id)),
                None => Some(self.add_folder(parent, name.as_ref())?),
            };
        }
        Ok(parent)
    }

    pub fn rename(&mut self, id: ItemId, name: impl Into<String>) -> Result<(), CollectionError> {
        self.get_mut(id)
            .ok_or(CollectionError::NotFound(id))?
            .set_name(name.into());
        Ok(())
    }

    /// Xoá item (xoá thư mục thì xoá cả bên trong) và trả lại item đã xoá.
    pub fn remove(&mut self, id: ItemId) -> Result<Item, CollectionError> {
        let (parent, index) = self.locate(id).ok_or(CollectionError::NotFound(id))?;
        Ok(self.container_mut(parent)?.remove(index))
    }

    /// Chuyển item vào `new_parent` (None = gốc) tại vị trí `index` (None = cuối).
    /// `index` tính theo danh sách đích *sau khi* đã lấy item ra.
    pub fn move_item(
        &mut self,
        id: ItemId,
        new_parent: Option<ItemId>,
        index: Option<usize>,
    ) -> Result<(), CollectionError> {
        let item = self.get(id).ok_or(CollectionError::NotFound(id))?;
        if let Some(target) = new_parent {
            if target == id || find(item.children(), target).is_some() {
                return Err(CollectionError::MoveIntoItself);
            }
            match self.get(target) {
                Some(Item::Folder(_)) => {}
                Some(_) => return Err(CollectionError::NotAFolder(target)),
                None => return Err(CollectionError::NotFound(target)),
            }
        }
        let item = self.remove(id)?;
        let dest = self.container_mut(new_parent)?;
        let at = index.unwrap_or(dest.len()).min(dest.len());
        dest.insert(at, item);
        Ok(())
    }

    /// Thêm collection `other` thành một thư mục mới (tên = `other.name`) trong `parent`
    /// (None = gốc) và trả về id thư mục đó. Mọi id bên trong được cấp lại cho khỏi trùng.
    /// Môi trường cùng tên thì gộp biến (biến nhập vào thắng); chưa chọn môi trường nào thì
    /// dùng môi trường đang chọn của `other`.
    pub fn merge(
        &mut self,
        other: Collection,
        parent: Option<ItemId>,
    ) -> Result<ItemId, CollectionError> {
        let mut next = self.next_id();
        let folder_id = next;
        next += 1;
        let mut items = other.items;
        renumber(&mut items, &mut next);
        self.container_mut(parent)?.push(Item::Folder(Folder {
            id: folder_id,
            name: other.name,
            items,
        }));
        for e in other.environments {
            match self.environments.iter_mut().find(|x| x.name == e.name) {
                Some(mine) => {
                    for v in e.variables {
                        match mine.variables.iter_mut().find(|x| x.name == v.name) {
                            Some(old) => *old = v,
                            None => mine.variables.push(v),
                        }
                    }
                }
                None => self.environments.push(e),
            }
        }
        if self.active_env.is_none() {
            self.active_env = other.active_env;
        }
        Ok(folder_id)
    }

    fn next_id(&self) -> ItemId {
        let mut max = 0;
        self.walk(|_, i| max = max.max(i.id()));
        max + 1
    }

    fn container_mut(&mut self, parent: Option<ItemId>) -> Result<&mut Vec<Item>, CollectionError> {
        match parent {
            None => Ok(&mut self.items),
            Some(pid) => match self.get_mut(pid) {
                Some(Item::Folder(f)) => Ok(&mut f.items),
                Some(_) => Err(CollectionError::NotAFolder(pid)),
                None => Err(CollectionError::NotFound(pid)),
            },
        }
    }

    // --- Đọc / ghi file ----------------------------------------------------------

    pub fn from_json(text: &str) -> Result<Self, CollectionError> {
        #[derive(Deserialize)]
        struct VersionOnly {
            version: u32,
        }
        let v: VersionOnly =
            serde_json::from_str(text).map_err(|e| CollectionError::Parse(e.to_string()))?;
        if v.version != FORMAT_VERSION {
            return Err(CollectionError::UnsupportedVersion(v.version));
        }
        let col: Collection =
            serde_json::from_str(text).map_err(|e| CollectionError::Parse(e.to_string()))?;
        col.validate()?;
        Ok(col)
    }

    /// Kiểm tra bất biến của file: id không trùng, tên môi trường không trùng.
    pub(crate) fn validate(&self) -> Result<(), CollectionError> {
        let col = self;
        let mut seen = std::collections::HashSet::new();
        let mut dup = None;
        col.walk(|_, i| {
            if !seen.insert(i.id()) && dup.is_none() {
                dup = Some(i.id());
            }
        });
        if let Some(id) = dup {
            return Err(CollectionError::DuplicateId(id));
        }
        for (i, e) in col.environments.iter().enumerate() {
            if col.environments[..i].iter().any(|o| o.name == e.name) {
                return Err(CollectionError::Parse(format!(
                    "môi trường '{}' bị trùng tên",
                    e.name
                )));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("Collection luôn serialize được")
    }

    pub fn load(path: &Path) -> Result<Self, CollectionError> {
        let text = fs::read_to_string(path)
            .map_err(|e| CollectionError::Io(format!("{}: {e}", path.display())))?;
        Self::from_json(&text)
    }

    /// Ghi an toàn: ghi file tạm cùng thư mục, flush xuống đĩa, rồi đổi tên đè lên file đích.
    pub fn save(&self, path: &Path) -> Result<(), CollectionError> {
        write_atomic(path, self.to_json().as_bytes(), || Ok(()))
            .map_err(|e| CollectionError::Io(format!("{}: {e}", path.display())))
    }
}

/// Cấp id mới liên tiếp từ `next` cho cả cây (thứ tự hiển thị).
pub(crate) fn renumber(items: &mut [Item], next: &mut ItemId) {
    for item in items {
        match item {
            Item::Folder(f) => {
                f.id = *next;
                *next += 1;
                renumber(&mut f.items, next);
            }
            Item::Request(r) => {
                r.id = *next;
                *next += 1;
            }
        }
    }
}

/// `before_rename` cho phép test giả lập lỗi ngay trước bước đổi tên.
pub(crate) fn write_atomic(
    path: &Path,
    data: &[u8],
    before_rename: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::other("đường dẫn không có tên file"))?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp: PathBuf = dir.join(format!(
        ".{}.tmp-{}",
        file_name.to_string_lossy(),
        std::process::id()
    ));

    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        before_rename()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn find(items: &[Item], id: ItemId) -> Option<&Item> {
    for item in items {
        if item.id() == id {
            return Some(item);
        }
        if let Some(found) = find(item.children(), id) {
            return Some(found);
        }
    }
    None
}

fn find_mut(items: &mut [Item], id: ItemId) -> Option<&mut Item> {
    for item in items {
        if item.id() == id {
            return Some(item);
        }
        if let Item::Folder(f) = item
            && let Some(found) = find_mut(&mut f.items, id)
        {
            return Some(found);
        }
    }
    None
}

fn locate(items: &[Item], parent: Option<ItemId>, id: ItemId) -> Option<(Option<ItemId>, usize)> {
    for (i, item) in items.iter().enumerate() {
        if item.id() == id {
            return Some((parent, i));
        }
        if let Some(found) = locate(item.children(), Some(item.id()), id) {
            return Some(found);
        }
    }
    None
}

fn path_of(items: &[Item], id: ItemId, path: &mut Vec<String>) -> bool {
    for item in items {
        path.push(item.name().to_string());
        if item.id() == id || path_of(item.children(), id, path) {
            return true;
        }
        path.pop();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "rest_tool-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn failed_write_keeps_old_file_and_leaves_no_temp() {
        let dir = temp_dir("atomic");
        let path = dir.join("c.json");
        fs::write(&path, "cũ").unwrap();

        let err = write_atomic(&path, b"moi", || Err(io::Error::other("giả lập mất điện")));
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "cũ");
        let leftovers: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "còn file tạm: {leftovers:?}");

        write_atomic(&path, b"moi", || Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "moi");
        fs::remove_dir_all(dir).unwrap();
    }
}
