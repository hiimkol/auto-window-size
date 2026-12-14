[English](README.md) | Tiếng Việt

# Auto Window Size

Ứng dụng chạy ngầm gọn nhẹ trên Windows (viết bằng Rust + Win32 API) giúp tự động phóng lớn cửa sổ khi nhận focus và khôi phục về kích thước ban đầu khi mất focus.

## Tính năng chính

- **Tự động phóng lớn & khôi phục**:
  - Khi một cửa sổ ứng dụng bình thường (có nút Maximize) nhận focus, app lưu lại kích thước/vị trí ban đầu và phóng lớn (`SW_MAXIMIZE`).
  - Khi chuyển sang cửa sổ khác, cửa sổ trước đó tự động trở về kích thước/vị trí ban đầu.
  - Tự động bỏ qua Taskbar, Start Menu, Desktop, popup/dialog, và các cửa sổ vốn đã Maximize sẵn từ trước.
- **Hiệu ứng nhận biết cửa sổ (Flash Active Window)**:
  - Tự động phủ mờ nhẹ toàn bộ khung cửa sổ (tan dần mượt trong ~480ms) cho các cửa sổ thuộc ứng dụng đang bị loại trừ khỏi Auto Resize (`Ctrl + Alt + B`), giúp nhận biết ngay cửa sổ đang active kể cả trên màn hình lớn.
  - Bật mặc định; có thể bật/tắt nhanh qua chuột phải icon Tray → **Flash Active Window**.
- **Bật/Tắt theo từng ứng dụng**:
  - Bấm **`Ctrl + Alt + B`** để Bật/Tắt tự động phóng to cho riêng ứng dụng đang focus.
- **Tạm dừng nhanh**:
  - Bấm **`Ctrl + Alt + P`** (hoặc chuột phải icon Tray → **Pause / Resume**) để tạm dừng/tiếp tục toàn bộ.
- **Icon System Tray đổi màu theo trạng thái**:
  - **Xanh dương**: Đang bật cho ứng dụng hiện tại.
  - **Cam**: Đang tắt riêng cho ứng dụng hiện tại (`Ctrl + Alt + B`).
  - **Xám**: Đang Pause toàn bộ (`Ctrl + Alt + P`).
- **Tự khởi động cùng Windows**: Chuột phải icon Tray → **Start with Windows**.
- **Single-instance**: Chặn mở trùng nhiều bản chạy song song.

## Build từ source

Yêu cầu đã cài Rust (`x86_64-pc-windows-gnu` hoặc `x86_64-pc-windows-msvc`):

```powershell
cargo build --release
```

File thực thi sau khi build nằm tại: `target/release/auto-window-size.exe`.
