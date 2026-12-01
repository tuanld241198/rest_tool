# 010 — Đo và giảm RAM của app

Người dùng yêu cầu (2026-12-01): test thử app, theo dõi RAM, tìm cách tối ưu.

## Tiêu chí chấp nhận

1. Có số đo RAM trước/sau cho GUI (idle, collection lớn, sau khi gửi) và CLI.
2. Xác định được RAM GUI đến từ đâu (driver đồ hoạ hay code app), có số đo chứng minh.
3. Working set GUI lúc rảnh giảm rõ rệt mà app vẫn dùng bình thường (rê chuột, cuộn, thu nhỏ/mở lại).
4. Logic "khi nào trả RAM" có unit test; lời gọi hệ điều hành có test trên Windows.
5. Không thêm crate mới, binary không tăng quá ngân sách.
