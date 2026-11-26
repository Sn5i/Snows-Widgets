# Code signing (free, via SignPath Foundation)

Unsigned installers make Windows show "Windows protected your PC" (SmartScreen). SignPath
Foundation signs open-source projects for free, with a certificate issued to the SignPath
Foundation, as long as the installer is built by CI from the public source.

## Status

1. **Done:** the installer is built on GitHub Actions (`.github/workflows/release.yml`) from this
   repository and the official OBS Studio 33.0.1 download (checksum-verified).
2. **To do:** apply at https://signpath.org (Open Source / "Apply for free code signing") with:
   - project: Snow's Widgets, https://github.com/Sn5i/Snows-Widgets
   - license: GPL-3.0-or-later (OSI-approved)
   - artifact: `SnowsWidgets_<version>_x64-setup.exe`, built by the "Build release" workflow
3. **After approval:** SignPath gives an organization id, a project slug and a signing policy, and
   connects to the repository. Add their API token as the repository secret `SIGNPATH_API_TOKEN`,
   then fill in the marked step in `release.yml`:

```yaml
      - uses: actions/upload-artifact@v4
        id: unsigned
        with:
          name: unsigned-installer
          path: release/*/SnowsWidgets_*_x64-setup.exe
      - uses: signpath/github-action-submit-signing-request@v1
        with:
          api-token: ${{ secrets.SIGNPATH_API_TOKEN }}
          organization-id: <from SignPath>
          project-slug: snows-widgets
          signing-policy-slug: release-signing
          github-artifact-id: ${{ steps.unsigned.outputs.artifact-id }}
          wait-for-completion: true
          output-artifact-directory: signed
      - run: ./tools/release.ps1 -Installer (Get-ChildItem signed -Recurse -Filter *.exe | Select-Object -First 1).FullName
```

The last line matters: signing changes the installer, so the auto-update signature in
`latest.json` must be made again for the signed file.
