# Vendored Gridcraft 依赖可行性 spike

日期：2026-12-26。范围：只读前向可行性实验，为 Sheets 冻结卡 `§6.4 HOLD` 提供材料；不修改产品源码、根 Cargo/lock、docs/plan/DELIVERY，不修改 `references/nekooffice` 工作树或 git 元数据，不 commit。

## 1. 产物

- `vendor/gridcraft/crates/*`（8 个固定 `04a1d839` crates：core/model/formula/functions/calc/numfmt/math/xlsx）
- `vendor/craft-libs/crates/*`（13 个固定 `d525cf04` crates：cfb/csv/drawingml/math/ods/offcrypto/opc/xls/xml/xlsx/sheet/odf/zip）
- `vendor/gridcraft/{LICENSE-APACHE,LICENSE-MIT,NOTICE}`、`vendor/craft-libs/{LICENSE-APACHE,LICENSE-MIT,NOTICE}`（原样随源码保留）
- `patches/xlsx-rowcol-ref.diff`（SHA-256 `1e87cb91292e835bf298744bd653e1199439cf46b8e372ffa834883fcf0d67d5`，已应用到 vendored `craft-xlsx/src/sheet.rs`）
- `Cargo.toml` + `Cargo.lock`：单个自包含 workspace 根（`probe` + 21 个 vendored crate），**无 `git+` 来源**
- `probe/`：无 UI 的最小只读 XLSX preview probe（`read_xlsx_with` + 等价 `XLSX_FUNCTIONS`/`is_known_function` + 显示用重算 + visible sheet/隐藏行列过滤 + bounded preview model）
- `manifest-diff/`：原始 manifest、归一化规则、逐文件 unified diff
- `PROVENANCE`、`PROVENANCE.hashes.txt`、`logs/`：命令、退出码、构建/运行日志、依赖统计

## 2. 关键数字

- vendored source：**13 MiB / 534 files**（含上游 tests/等随 crate 文件；不含 probe/target）
- workspace lock：**151 packages = 129 registry + 22 local path，0 git sources**
- 产品根 `Cargo.lock` 当前没有的 name+version：**95**（其中 22 个 local path + **73 个 registry**）
- 离线缓存：`references/nekooffice/.spike-gridcraft/cargo-home` **738 MiB**（复用既有缓存；无新增下载）
- probe target（复用项目 ignored target 下独立目录）：**976 MiB**
- 构建时间：首次 `cargo check --offline` 18.05s；随后 `cargo build --locked --offline` 24.96s；最终 manifest 调整后 `check-final` 8.68s / `build-final` 16.96s（target 已有缓存，非全新冷构建）
- probe 输出：`tdf122336.xlsx` 22 stored cells（19 非空 + 3 空文本）、warnings 0、A2=`12/25/2018`；`3d-reference.xlsx` 2 sheets / 35 cells / 跨表公式重算值正确；`tdf121887.xlsx` warnings 1（`no styles part`，符合产品已知限制的良性 warning 样本）

## 3. 命令与退出码

```bash
export CARGO_HOME="$ROOT/references/nekooffice/.spike-gridcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nko-sheets-vendor-probe"
export CARGO_INCREMENTAL=0
cd "$ROOT/spikes/nekooffice-gridcraft/vendor-probe"

# 1) 直接从 vendored manifests 生成新锁：exit 101（见 §4 阻塞）
cargo generate-lockfile --offline
# 2) 以既有 spike Cargo.lock 为种子，去掉 craft-libs git source 行后离线更新路径图
cargo check --offline --workspace
# 3) 最终锁定离线构建
cargo build --locked --offline --workspace
# 4) probe
cargo run --locked --offline -p vendor-probe -- ../samples/tdf122336.xlsx
cargo run --locked --offline -p vendor-probe -- ../samples/3d-reference.xlsx
cargo run --locked --offline -p vendor-probe -- ../samples/tdf121887.xlsx
```

完整日志/退出码见 `logs/exit-codes.txt`、`logs/*.log`、`logs/*.exit-code`。最终 `build-final.exit-code = 0`，运行 probe 均 exit 0。

## 4. 阻塞、风险与建议

1. **`serde = "=1.0.229"` 在 rsproxy index 已 yanked，`cargo generate-lockfile --offline` exit 101**（`logs/generate-lockfile.log`）。本 spike 通过复制固定 spike `Cargo.lock` 并删除 craft-libs git source 行，再 `cargo check --offline` 更新路径图绕过；最终 `--locked --offline` 构建成功。**HOLD 决策必须二选一**：产品根 `Cargo.lock` 保留既有 `serde 1.0.229`（推荐，不重新生成 lock），或明确批准将 serde 升到可用版本；不能假设产品 offline `generate-lockfile` 可行。
2. **单 workspace 变体可行**：本 spike 用一个自包含根 workspace（21 vendor crates + probe）并归一化 manifest，构建/lock 最简；它不等同于冻结卡 §6.4 描述的两个 vendor 根 workspace。若产品必须保留两个独立 vendor 根，需要另测交叉 path/lock；建议直接用单 vendor workspace 并更新 HOLD 清单。
3. **Manifest 归一化必须纳入批准**：为单 workspace 归一化了 package 继承字段（version/edition/license/rust-version/repository）、剥离 dev-dependencies，删去 craft-odf 未用的 `text` optional 依赖、craft-zip 未用的 lenient optional 依赖并保留空 feature 名避免 cfg 警告；`craft-xlsx` 使用上游 workspace 继承 manifest + 应用补丁，不再有 git deps。逐文件差异见 `manifest-diff/`。
4. **剩余构建警告**：最终 build 只有 `gridcraft-calc` 的 `log` 与 `gridcraft-core` 的 `thiserror` `unused_dependencies` 警告（非致命；若产品 `clippy -D warnings` 将其升级，需决定移除 workspace 依赖或记录 allow）。`craft-zip`/`craft-odf` 的 unexpected-cfg 警告已通过空 feature 名消除。
5. **零缺失依赖**：所有 151 packages 均从既有 cargo-home 离线解析；无网络/git 访问。root `Cargo.lock` 仅需加入本地路径包边与现有缓存里已有的 registry 版本。
6. **Probe 不等同产品**：probe 不实现产品的 `ReadReport.warnings` 空 allowlist 拒绝策略（因此 `tdf121887.xlsx` 仍打印预览并显示 warnings=1）；它只验证 vendored 依赖/读取入口/重算/预览模型可行性。

## 5. 产品根接入清单（HOLD 批准时）

根 `Cargo.toml` 需：

- `[workspace] members` 增加 `crates/nekooffice-sheets` + 下列 **21** 个 vendored 成员：
  - `vendor/gridcraft/crates/{core,model,formula,functions,calc,numfmt,math,xlsx}`
  - `vendor/craft-libs/crates/{cfb,csv,drawingml,math,ods,offcrypto,opc,xls,xml,xlsx,sheet,odf,zip}`
- `[workspace.dependencies]` 增加同名 path 映射与冻结外部版本（本目录 `Cargo.toml` 是可直接采用的样例；含 `thiserror =2.0.21`、`serde =1.0.229`、`serde_json =1.0.154`、`chrono =0.4.45`、`log =0.4.34`、`regex =1.13.1`、`quick-xml =0.42.0`、`zip ={=9.8.2, default-features=false, features=["deflate"]}`、`sha1 =0.11.0`、`sha2 =0.11.1`、`md5(md-5)=0.10.6`、`kurbo =0.13.1`、`ratex-* =0.1.14`）。
- `crates/nekooffice-sheets/Cargo.toml` path 依赖上述 8 个 `gridcraft-*`；按冻结卡保留 `zip` 精确 feature、`quick-xml` 0.42.0、`gridcraft-functions`/`gridcraft-calc` 直接依赖。

根 `Cargo.lock` 需：新增 **22** 个 local path package（21 vendor + `nekooffice-sheets`）及 **73** 个相对当前产品 lock 尚缺的 registry name+version；最终 151-package 闭包已在本 spike lock 中给出（`logs/local-packages.txt`、`logs/new-registry-or-local-vs-product.txt`）。**不要用 `cargo generate-lockfile --offline` 重建**（yanked serde 阻塞）；应由 integration owner 将本 lock 的包边合并，保留 `serde 1.0.229`。

## 6. 回退与清理边界

本 spike 只新增 `spikes/nekooffice-gridcraft/vendor-probe/` 及其在项目 ignored target 的 `nko-sheets-vendor-probe/` 构建目录；没有修改任何产品、docs、plan、DELIVERY、根 Cargo 或 `references/nekooffice` 工作树/git。回退删除 `vendor-probe/` 与 `apps/desktop/src-tauri/target/nko-sheets-vendor-probe/` 即可，无用户数据/进程副作用。
