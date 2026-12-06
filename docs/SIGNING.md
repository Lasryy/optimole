# Signing OptiMole.exe

Unsigned executables trigger Windows SmartScreen ("Windows protected your PC"). The release workflow signs
`OptiMole.exe` and `optimole-cli.exe` automatically **once a signing account is configured**; until then it
publishes unsigned builds.

## Option A — Azure Trusted Signing (about 10 $/month)

Microsoft's managed signing service; the certificate never leaves Azure.

1. Create an Azure account, then a **Trusted Signing account** and an **identity validation**
   (individual developers are accepted in supported countries).
2. Create a **certificate profile** (Public Trust).
3. Create an **App registration** with a *federated credential* for GitHub Actions
   (repository `Lasryy/optimole`, entity: tag), and give it the role
   *Trusted Signing Certificate Profile Signer* on the signing account.
4. In GitHub → Settings → Secrets and variables → Actions, add:

| Secret | Value |
|---|---|
| `AZURE_CLIENT_ID` | App registration (client) ID |
| `AZURE_TENANT_ID` | Directory (tenant) ID |
| `AZURE_SUBSCRIPTION_ID` | Subscription ID |
| `AZURE_SIGNING_ENDPOINT` | e.g. `https://weu.codesigning.azure.net/` |
| `AZURE_SIGNING_ACCOUNT` | Trusted Signing account name |
| `AZURE_SIGNING_PROFILE` | Certificate profile name |

The next `v*` tag is signed automatically.

## Option B — SignPath Foundation (free for open source)

Apply at signpath.org with the repository link. Once accepted, their GitHub action replaces the Azure steps in
`.github/workflows/release.yml`.

## Note

Even signed builds build SmartScreen reputation over the first downloads; the warning fades as more people run
the same signed file.
