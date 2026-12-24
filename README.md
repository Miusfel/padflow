# PadFlow

> 用现代 Rust 构建的 **Windows & macOS** 手柄 AI 控制台 —— 专为 **Antigravity (反重力)** 与 **ChatGPT / Codex 桌面版** 打造的零注入原生手柄交互工具。

## 核心特性

- **纯 Rust 现代技术栈（Edition 2024）**：轻量单文件原生 GPU 渲染 GUI（`eframe` / `egui`），无需 Electron / WebView 运行时。
- **零代码注入（Zero Code Injection）**：
  - **Windows**：原生 `XInput`（蓝牙 / 2.4G / 有线全后台响应 + 蓝牙/电量指示）+ Windows UI Automation (`IUIAutomation`) + `SendInput` + 原生 Win32 透明鼠标穿透高亮框。
  - **macOS**：原生 IOKit HID / GameController（蓝牙 / USB）+ Apple `CoreGraphics` (`CGEvent`) + `AXUIElement` 辅助功能 API + 系统苹方字体。
- **应用自带语音听写（Push-to-Talk）**：按住右扳机 `RT` 直接触发 Antigravity（`Record voice memo`）或 ChatGPT 桌面版（`听写`）自带麦克风，松开即结束听写，无需忍受系统语音输入。
- **左摇杆模拟力度控速选对话**：
  - 按摇杆推力大小非线性连续调速（轻推慢选、重推高速浏览、松手立即刹停）。
  - 自带原生 Win32 透明鼠标穿透蓝色高亮框，不抢鼠标、不抢焦点、绝不跳项。
  - 按下左摇杆（`L3`）直接进入当前预选对话。
- **右摇杆独立滚动主对话区**：无论鼠标停在哪里，右摇杆始终平滑滚动当前主对话内容区。
- **ChatGPT ↔ Codex 一键切换**：在 ChatGPT 桌面版中按左肩键 `LB` 一键切换 ChatGPT 与 Codex 模式（在 PadFlow / Antigravity 中默认无动作）。
- **交互式图形化改键界面**：实时手柄按键高亮视图，支持按前台进程自动切换方案（Auto-Profile）、短按 / 松开 / 长按 / 连发配置、自定义快捷键与常用 Prompt 宏，以及一键同步到全部方案。

## 默认键位（适配北通鲲鹏20精英版 / XInput 手柄）

| 按键 | 全局 / Antigravity | ChatGPT 桌面版 |
| :--- | :--- | :--- |
| **右扳机 `RT`** | 按下启动 / 松开结束应用自带听写 | 按下启动 / 松开结束应用自带听写 |
| **左扳机 `LT`** | 按词删除（`Ctrl+Backspace`，支持连发） | 按词删除（`Ctrl+Backspace`，支持连发） |
| **左肩键 `LB`** | 无动作 | 一键切换 `ChatGPT ↔ Codex` 模式 |
| **右肩键 `RB`** | 切换窗口（`Alt+Tab`） | 切换窗口（`Alt+Tab`） |
| **左摇杆上下** | 力度控速选择左侧历史对话（蓝框高亮） | 力度控速选择左侧历史对话（蓝框高亮） |
| **左摇杆下压 `L3`** | 进入当前预选对话 | 进入当前预选对话 |
| **右摇杆上下** | 平滑滚动主对话内容区 | 平滑滚动主对话内容区 |
| **`A` / `B`** | 发送（`Enter`） / 取消（长按撤销） | 发送（`Enter`） / 取消（长按撤销） |
| **`X`** | 短按按词删除 / 长按清空输入框 | 短按按词删除 / 长按清空输入框 |
| **`Start (Menu)`** | 新建对话（`Ctrl+N`） | 新建对话（`Ctrl+Shift+O`） |

> 提示：如果后台运行着 Steam，建议在 **Steam → 设置 → 控制器 → 桌面布局** 中禁用桌面配置，避免 Steam 拦截手柄按键。

## 项目结构

```text
padflow/
├── crates/
│   ├── padflow-core   # 按键/动作模型、短按/松开/长按/连发状态机、TOML 配置管理
│   ├── padflow-input  # 基于 gilrs (Windows XInput) 的手柄事件与模拟摇杆读取
│   ├── padflow-win    # Win32 SendInput、前台窗口识别、UI Automation 与透明高亮框
│   └── padflow-app    # 原生 egui 图形化改键界面与后台引擎
└── Cargo.toml
```

## 构建与运行

支持 **Windows 10/11** 与 **macOS (Apple Silicon / Intel)**，需要 Rust 工具链（Edition 2024）：

```bash
cargo run --release -p padflow-app
```

- **Windows 配置文件路径**：`%APPDATA%\PadFlow\PadFlow\config\config.toml`
- **macOS 配置文件路径**：`~/Library/Application Support/dev.PadFlow.PadFlow/config.toml`
- **macOS 首次运行提示**：
  1. 若从 GitHub Release 下载自签名的 `PadFlow.app` 遇到 Gatekeeper 提示，执行一次 `xattr -dr com.apple.quarantine PadFlow.app`（或在「系统设置 → 隐私与安全性」点击「仍要打开」）。
  2. 请在 **系统设置 → 隐私与安全性 → 辅助功能** 中允许 `PadFlow`（用于触发应用自带听写、模式切换和全局快捷键）。

## 发布签名（GitHub Actions Secrets）

Release 工作流支持对 **Windows `.exe`**（`signtool` SHA-256）和 **macOS `PadFlow.app`**（`codesign`）自动签名，只需在仓库 `Settings → Secrets and variables → Actions` 配置以下两个加密 Secret：
- `SIGNING_CERT_P12_B64`：PKCS#12 (`.p12`) 证书文件的 Base64 编码
- `SIGNING_CERT_PASSWORD`：`.p12` 证书密码

## 许可证

本项目采用 **MIT + NO CLAUDE License (MITNC-1.0)** 许可，详见 [LICENSE](LICENSE)。
