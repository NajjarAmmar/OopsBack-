# Security policy

## Supported versions

OopsBack has no releases yet. Only the latest code on `main` is supported.

## Reporting a problem

Please do not describe a security problem in a public issue. Use **Report a
vulnerability** on the repository's **Security** tab on GitHub. If that button is
missing, open an issue that only asks for a private contact, with no details.

Please include what you did, what happened, and your Windows version. Never
attach a real disk image: it can contain private files.

## What matters most

- Anything that writes to the drive being scanned
- Deleting, or offering to delete, a protected or wrong file
- A recovered file being written outside the chosen output folder
- A crash or memory problem caused by a damaged or hostile disk
- Any network access by the app

The full list is in the [threat model](docs/THREAT_MODEL.md).
