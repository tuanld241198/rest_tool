# Skills riêng của rest_tool

| Skill | Gọi bằng | Việc |
|-------|----------|------|
| [codegraph-update](codegraph-update/SKILL.md) | `/codegraph-update` | Cập nhật lại index CodeGraph |
| [resume-work](resume-work/SKILL.md) | `/resume-work` | Làm tiếp việc dở dang với ít token nhất |
| [bat-dau](bat-dau/SKILL.md) | `/bat-dau` | Bắt đầu yêu cầu: pull dev, tạo nhánh riêng, tra CodeGraph (bắt buộc) |
| [ket-thuc](ket-thuc/SKILL.md) | `/ket-thuc` | Kết thúc yêu cầu: verify, report, commit, push nhánh; người dùng tự tạo PR (bắt buộc) |
| [release](release/SKILL.md) | `/release` | Pull master, tạo nhánh `release_<version>`, verify, build bản cài Inno Setup, push nhánh |

Mỗi skill là một thư mục con có file `SKILL.md`:

```
.claude/skills/<tên-skill>/
├── SKILL.md      # bắt buộc: frontmatter (name, description) + hướng dẫn
└── ...           # tuỳ chọn: template, script, tài liệu tham khảo
```

Mẫu `SKILL.md`:

```markdown
---
name: ten-skill
description: Skill làm gì, và dùng khi nào (những câu người dùng hay nói để kích hoạt nó).
---

# Hướng dẫn

1. ...
```

- `description` quyết định khi nào Claude tự dùng skill, nên viết cụ thể.
- Gọi trực tiếp bằng `/ten-skill`.
- Skill mới thường cần mở phiên Claude Code mới mới hiện ra.
