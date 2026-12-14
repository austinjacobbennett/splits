# Making `splits.exe` Trusted by Windows (Eliminating SmartScreen / Smart App Control Blocks)

Windows SmartScreen and Windows 11 Smart App Control block unsigned `.exe` binaries downloaded from the internet. `splits.exe` already embeds a valid Windows icon (`assets/splits.ico`), PE version metadata, and an `asInvoker` UAC manifest (`build.rs`) to minimize false positives. To eliminate SmartScreen / Smart App Control warnings for **every user who downloads `splits.exe`**, enable **Microsoft Azure Trusted Signing** in GitHub Actions:

## Option A: Microsoft Azure Trusted Signing (~$9.99/mo, Instant Trust)

1. In the Azure Portal, create a **Trusted Signing Account** and complete Identity Validation (available to US/Canada individuals and organizations).
2. Create a **Public Trust** Certificate Profile inside that account.
3. Create an Entra ID App Registration with **Trusted Signing Certificate Profile Signer** role on your account, and configure Federated Credentials (OIDC) for your GitHub repository `austinjacobbennett/splits`.
4. Add these 6 repository secrets in GitHub (**Settings → Secrets and variables → Actions**):
   - `AZURE_CLIENT_ID`
   - `AZURE_TENANT_ID`
   - `AZURE_SUBSCRIPTION_ID`
   - `AZURE_SIGNING_ENDPOINT` (e.g. `https://eus.codesigning.azure.net/`)
   - `AZURE_SIGNING_ACCOUNT`
   - `AZURE_SIGNING_PROFILE`
5. Push a new release tag (e.g. `git tag v0.2.1 && git push origin v0.2.1`). [`.github/workflows/release.yml`](../.github/workflows/release.yml) automatically detects those secrets, Authenticode-signs `splits.exe`, and publishes the signed binary to GitHub Releases.

## Option B: Microsoft Store (MSIX, ~$19 One-Time Individual Fee)

Package `splits.exe` as an `.msix` and submit to Microsoft Partner Center. Microsoft signs your release with its own store certificate automatically—zero SmartScreen warnings on Windows 10/11.

## Option C: Running Unsigned Dev Builds Locally

- **Unblock downloaded `.exe`:** Right-click `splits.exe` → **Properties** → check **Unblock** → **Apply** (or run `Unblock-File .\splits.exe` in PowerShell).
- **Or compile locally:** `winget install Rustlang.Rustup`, restart PowerShell, then `cargo run --release` (locally compiled binaries do not receive Windows' internet Mark-of-the-Web).
