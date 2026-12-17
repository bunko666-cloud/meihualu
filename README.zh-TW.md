<p align="center">
  <img src="assets/meihualu-logo.png" alt="meihualu logo" width="180" />
</p>

<h1 align="center">meihualu（台灣梅花鹿）</h1>

<p align="center">
  <strong>以 Rust (pgrx) 打造的 PostgreSQL 事件漏斗（<code>windowFunnel</code>）、留存、Session 切分與路徑轉換擴充</strong>
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="https://bunko666-cloud.github.io/projects/">開源專案總覽</a> ·
  <a href="LICENSE">Apache-2.0</a>
</p>

---

**`meihualu`（台灣梅花鹿）** 把產品分析最常用的 ClickHouse 風格 **`windowFunnel` 事件漏斗**、**留存分析**、**Session 切分** 與 **使用者行為路徑轉換** 直接帶進 PostgreSQL 19，全數 14 個函式零 SPI 且標記 `IMMUTABLE PARALLEL SAFE`。

## 驗證與單核基準測試

於 Rocky Linux 10.3 (`x86_64`)、PostgreSQL 19.0、Rust `1.100.1`、`pgrx 0.19.5`、`max_parallel_workers_per_gather = 0`、5 次中位數（2 萬名獨立使用者 × 25 筆事件 = 50 萬筆事件）：

- **Python Oracle 驗證**：**526 / 526 全部通過**，0 失敗，`max_abs_err = 0.000e+00`。

| 測試項目 | `meihualu` (ms) | Pure SQL (ms) | 加速倍數 | Checksum |
|---|---:|---:|---:|:---:|
| Q1 4 步 `windowFunnel` 文字版（50 萬事件） | **32.41** | 697.79 | **21.53×** | EXACT |
| Q2 4 步 `windowFunnel` 整數版（50 萬事件） | **28.09** | 611.09 | **21.76×** | EXACT |
| Q3 30 分鐘逾時 Session 數（50 萬事件） | **11.32** | 170.92 | **15.09×** | EXACT |
| Q4 含 Session 斷開與去重路徑轉換（50 萬事件） | **47.38** | 248.82 | **5.25×** | EXACT |

## 授權條款

Apache License 2.0，詳見 [LICENSE](LICENSE)。
