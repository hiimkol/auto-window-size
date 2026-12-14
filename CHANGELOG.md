# Changelog

## Unreleased

### Added
- **Flash Active Window:**
  - Khi chuyển sang cửa sổ thuộc ứng dụng đang bị loại trừ khỏi Auto Resize (`disabled_apps`, tắt bằng `Ctrl + Alt + B`), tự động phủ mờ nhẹ toàn bộ khung cửa sổ (`#0078D4`, ~18% opacity) khớp chính xác qua `DwmGetWindowAttribute` (`DWMWA_EXTENDED_FRAME_BOUNDS`), bỏ qua Taskbar/Desktop/cửa sổ hệ thống.
  - Hiệu ứng hiện nhanh rồi tan dần mượt (ease-out) trong `~480ms`.
  - Bật mặc định, có tùy chọn bật/tắt **Flash Active Window** trong menu chuột phải ở System Tray và lưu trạng thái vào `%APPDATA%\AutoWindowSize\flash_border.txt`.
- **Persistent Debug Log & Export Debug Info:**
  - Tự động ghi log các sự kiện cửa sổ (`FG_CHANGE`, `MAXIMIZE`, `SKIP_MAXIMIZE`, `RESTORE`) vào `<thư_mục_app>\logs\debug.log` (fallback sang `%APPDATA%\AutoWindowSize\logs\debug.log` nếu không có quyền ghi), tự xoay vòng sang `debug.log.old` khi vượt quá ~1MB.
  - Thêm mục **Export Debug Info** trong menu chuột phải ở System Tray để xuất file `auto-window-size-debug.md` (chứa phiên bản app, Windows build, thông số màn hình, trạng thái app và 200 dòng log gần nhất — không chứa tiêu đề cửa sổ hay thông tin user nhạy cảm) và tự động mở file lên.

### Fixed
- **Click nút Maximize trên cửa sổ chưa focus bị phóng to rồi thu nhỏ lại ngay:** Trong `handle_foreground_change` (`src/main.rs`), nếu chuột trái (`VK_LBUTTON`) đang được nhấn giữ khi chuyển focus, việc gọi `ShowWindow(SW_MAXIMIZE)` được trì hoãn 150ms qua `SetTimer` / `WM_TIMER` để Windows xử lý xong cú click nút Maximize trước, tránh xung đột phóng to kép làm cửa sổ bị Restore lại.
