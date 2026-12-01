# Releasing a version

GitHub Releases is the main channel. winget, Scoop and the Microsoft Store are all fed from the
files of a published GitHub release.

## 1. Prepare

1. Set the new version (e.g. `1.1.0`) in all three places: `package.json`, `src-tauri/Cargo.toml`
   and `src-tauri/tauri.conf.json`.
2. Add a section to `CHANGELOG.md`.
3. Run the checks for what changed (`tests\e2e\run_e2e.py <groups>`), then `python -I tests\report.py`.
   Commit the refreshed `ACCEPTANCE.md`.

## 2. Build and publish on GitHub

```powershell
git commit -am "Paperlight 1.1.0"
git tag v1.1.0
git push origin master v1.1.0
```

The **Release** workflow builds on GitHub's Windows machines and creates a **draft** release
containing:

- `Paperlight_1.1.0_x64-setup.exe`: the installer
- `Paperlight_1.1.0_x64-portable.zip`: just `paperlight.exe`, used by Scoop
- `SHA256SUMS.txt`

Download the installer from the draft, install it over your current copy and try it. Then press
**Publish release**. Nothing is public before that.

## 3. winget

```powershell
packaging\winget\make-manifests.ps1 -Version 1.1.0
```

- **First release:**
  `wingetcreate submit --token <GitHub token> packaging\out\winget\manifests\s\SdSarthak\Paperlight\1.1.0`.
  This opens a pull request to microsoft/winget-pkgs. Microsoft's bots validate it, and a
  moderator merges it, usually within a few days.
- **Later releases:**
  `wingetcreate update SdSarthak.Paperlight -v 1.1.0 -u <installer URL> --submit --token <token>`.

`wingetcreate` is installed with `winget install Microsoft.WingetCreate`. The token is a
fine-grained GitHub token with `public_repo` access. Keep it out of this repo.

## 4. Scoop

```powershell
packaging\scoop\make-manifest.ps1 -Version 1.1.0
```

Copy `packaging\out\scoop\bucket\paperlight.json` into the bucket repo
(`SdSarthak/scoop-bucket`, folder `bucket\`) and push. Users install with:

```powershell
scoop bucket add sdsarthak https://github.com/SdSarthak/scoop-bucket
scoop install paperlight
```

## 5. Microsoft Store

One-time setup in [Partner Center](https://storedeveloper.microsoft.com) (the individual account
is free):

1. Reserve the name **Paperlight**.
2. Fill in the listing: description, at least one screenshot, category Productivity, and the
   privacy policy URL `https://github.com/SdSarthak/paperlight/blob/master/PRIVACY.md`.
3. Answer the age-rating questions.
4. From **Product identity**, copy `Package/Identity/Name`, `Package/Identity/Publisher` and
   `Package/Properties/PublisherDisplayName`.

Each version:

```powershell
packaging\msix\make-msix.ps1 -Version 1.1.0 -IdentityName "<Name>" -Publisher "CN=<...>" -PublisherDisplayName "<...>"
```

Upload `packaging\out\msix\Paperlight_1.1.0_x64.msix` in a new submission. The Store signs MSIX
packages itself, so no certificate is needed. Certification usually takes 1 to 3 days.

## Code signing (later)

The installer and portable exe are unsigned, so Windows SmartScreen warns the first time people
run them. Options available to an individual developer in India:

| Option | Cost | Publisher shown |
|---|---|---|
| SignPath Foundation | free for open-source projects; they approve the project first | SignPath Foundation |
| Certum Open Source Code Signing | roughly €70 to €360/year (card or cloud key) | your name |
| OV certificate (Sectigo, SSL.com, …) | about $150 to $300/year, cloud or hardware key | your name |

Azure Artifact Signing (formerly Trusted Signing) is limited to individuals in the US and Canada.
To add signing, set `bundle > windows > signCommand` in `src-tauri/tauri.conf.json` to the
provider's signing tool, and store its credentials as GitHub Actions secrets.
