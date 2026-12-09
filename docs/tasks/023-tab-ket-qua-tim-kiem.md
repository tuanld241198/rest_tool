# 023 — Giữ kết quả khi đổi request, thanh tab, tìm request theo URL

Người dùng (2026-12-09):

- Chuyển từ request này sang request khác rồi quay lại, kết quả gọi request bị mất.
- Muốn một thanh ngang hiện các request đang mở (tab).
- Muốn tìm kiếm: nhập chữ để ra các request có URL khớp.

## Thiết kế

- Request đã mở thành tab (`AppState::tabs`). Kết quả (thành công hoặc lỗi) của tab không đang xem
  được cất lại (chuyển, không chép) và hiện khi quay về. Chấm "có kết quả chưa xem" chỉ dành cho kết
  quả về lúc đang ở request khác (cờ `unseen`).
- Giới hạn RAM: chỉ tab đang mở giữ kết quả. Đóng tab (× hoặc chuột giữa) bỏ kết quả và huỷ request
  đang chạy của tab đó. Tối đa `MAX_TABS = 10` tab; mở thêm thì đóng tab cũ nhất không đang chạy.
- Bấm lại request đang mở không làm gì (trước đây xoá kết quả đang hiện).
- Thanh tab nằm trên editor và response (bên phải cột trái); chưa mở tab nào thì không vẽ.
  Mỗi tab: badge method, tên (cắt ở 160 px), dấu đang chạy/có kết quả, nút ×; rê chuột thấy URL.
- Ô "Tìm theo URL…" đầu cột trái: có chữ thì cây được thay bằng danh sách phẳng các request có URL
  chứa chuỗi đó (không phân biệt hoa thường, so với URL thô chưa thay biến), mỗi dòng có URL bên dưới.

## Tiêu chí chấp nhận

1. Kết quả đã xem còn nguyên khi sang request khác rồi quay lại; lỗi cũng vậy; bấm lại request đang
   mở không xoá kết quả — `state::tests::result_survives_switching_tabs_and_back`,
   `ui::tests::tab_bar_switches_keeps_result_and_closes`.
2. Thanh tab hiện các request đã mở, bấm để chuyển, × để đóng —
   `ui::tests::tab_bar_switches_keeps_result_and_closes`.
3. Đóng tab bỏ kết quả, huỷ job; đóng tab đang xem chuyển sang tab bên phải/trái, hết tab về nháp —
   `state::tests::closing_tab_frees_result_cancels_job_and_selects_neighbour`,
   `state::tests::closing_selected_tab_picks_right_then_left`.
4. Số tab bị giới hạn, tab đang chạy không bị đóng tự động —
   `state::tests::tabs_are_capped_and_oldest_idle_tab_is_dropped`; xoá request đóng tab của nó —
   `state::tests::deleting_request_closes_its_tab`.
5. Tìm theo URL không phân biệt hoa thường, kể cả chữ có dấu —
   `state::tests::find_requests_matches_url_case_insensitively`; ô tìm thay cây bằng kết quả, bấm để
   mở — `ui::tests::request_filter_lists_matching_urls_and_opens_on_click`.
6. Verify PASS, RAM trong ngân sách.
7. Góp ý 1: thanh tab không có thanh trượt; nút mũi tên cuối thanh liệt kê mọi tab, có "Đóng tất cả tab" và "Đóng tab khác" (cả ở menu chuột phải tab) — `ui::tests::tab_menu_arrow_lists_tabs_and_closes_all`, `state::tests::close_other_and_all_tabs`.
