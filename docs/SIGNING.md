# Code signing (not enabled)

OptiMole releases are **not code-signed**, so Windows SmartScreen shows "Windows protected your PC" the first
time; users click **More info → Run anyway**. Each release ships a `SHA256SUMS.txt` so the files can be checked.

Signing requires an account with a signing provider, which this project doesn't use for now:

- **SignPath Foundation**: free for open-source projects, after an application.
- **Azure Trusted Signing**: paid (about 10 $/month).

Either one can be added later as a step in `.github/workflows/release.yml`, between "Collect binaries" and
"Checksums".
