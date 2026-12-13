# Changelog

## Unreleased

### Fixed
- **Click nút Maximize trên cửa sổ chưa focus bị phóng to rồi thu nhỏ lại ngay:** Trong `handle_foreground_change` (`src/main.rs`), nếu chuột trái (`VK_LBUTTON`) đang được nhấn giữ khi chuyển focus, việc gọi `ShowWindow(SW_MAXIMIZE)` được trì hoãn 150ms qua `SetTimer` / `WM_TIMER` để Windows xử lý xong cú click nút Maximize trước, tránh xung đột phóng to kép làm cửa sổ bị Restore lại.
