# Polaris 代码签名（Authenticode）方案

状态（2027-01-02）：**未签名**。已安装的 `C:\Users\d2129\AppData\Local\Polaris\desktop-agent-platform.exe` 与 0.2.21 安装包 `Get-AuthenticodeSignature` 均为 `NotSigned`；本机没有可用的代码签名证书，也没有配置签名密钥。

注意：Tauri Updater 的 minisign `.sig`（CI secret `TAURI_SIGNING_PRIVATE_KEY`）只用于自动更新校验，不等于 Authenticode 代码签名，Windows SmartScreen 仍会把安装包标记为未知发布者。

## 可行方案

| 方案 | 适用 | 说明 |
|---|---|---|
| SignPath Foundation | 开源项目（推荐） | 对符合资格的开源项目免费提供代码签名证书与签名服务；需要在 SignPath 申请项目、接入 CI 上传/签署流程 |
| SignPath / SSL.com 等 OV 证书 | 通用 | 需要企业/个人资质验证，证书存放在 HSM/云签名服务；CI 使用云签名 |
| Azure Trusted Signing | 通用 | 微软托管的签名服务，按需计费；需完成组织验证（个人开发者有地区与时长限制） |
| 自签名证书 | 仅内部测试 | 不解决 SmartScreen 警告，用户机器需手动信任根证书；**不建议作为发布方案** |

## 接入位置（选定方案后）

- Tauri 2 的 Windows 签名配置在 `src-tauri/tauri.conf.json` 的 `bundle.windows` 下：
  - `certificateThumbprint` + `digestAlgorithm`（证书在 CI 证书存储中时），或
  - `signCommand`（调用 SignPath / Azure Trusted Signing / signtool 的包装命令）。
- 证书与口令只能放在 GitHub Actions Secrets，不能进仓库。
- 现有工作流 `.github/workflows/ci.yml` 只构建并上传 NSIS 安装包，未执行 Authenticode 签名；未接入的原因见上面的“未签名”。

## 验收方式

签名接入后应验证：

1. `Get-AuthenticodeSignature <安装包>` 为 `Valid`，签名者名称符合预期。
2. 双击安装不再显示未知发布者；安装后的 `desktop-agent-platform.exe` 同样为 `Valid`。
3. 自动更新 minisign 校验仍通过（与 Authenticode 互不替代）。

在此之前，发布说明里应继续写明安装包未做 Authenticode 签名。
