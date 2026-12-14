English | [Tiếng Việt](README.vi.md)

# Auto Window Size

A lightweight Windows background utility (written in Rust + Win32 API) that automatically maximizes a window when focused and restores it to its original size and position when it loses focus.

## Features

- **Auto Maximize & Restore**:
  - When a normal application window (with a Maximize button) gains focus, its original size/position is saved and the window is maximized (`SW_MAXIMIZE`).
  - When switching to another window, the previous window is automatically restored to its original size/position.
  - Automatically skips the Taskbar, Start Menu, Desktop, popups/dialogs, and windows that were already maximized.
- **Flash Active Window**:
  - Highlights windows belonging to apps excluded from Auto Resize (`Ctrl + Alt + B`) with a subtle translucent tint flash (~480ms smooth fade-out), making it easy to spot active windows even on large monitors.
  - Enabled by default; toggleable via right-click Tray icon → **Flash Active Window**.
- **Per-App Toggle**:
  - Press **`Ctrl + Alt + B`** to toggle auto-resize ON/OFF for the currently focused application.
- **Quick Pause**:
  - Press **`Ctrl + Alt + P`** (or right-click the Tray icon → **Pause / Resume**) to pause or resume globally.
- **Dynamic System Tray Icon**:
  - **Blue**: Auto-resize is ON for the current app.
  - **Orange**: Auto-resize is OFF for the current app (`Ctrl + Alt + B`).
  - **Gray**: Globally paused (`Ctrl + Alt + P`).
- **Start with Windows**: Right-click the Tray icon → **Start with Windows**.
- **Single-instance**: Prevents running multiple duplicate instances.

## Build from Source

Requires Rust (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`):

```powershell
cargo build --release
```

The compiled executable will be at `target/release/auto-window-size.exe`.
