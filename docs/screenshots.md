# Screenshots

The 8 canonical showcase captures below (`docs/assets/shiv-*.webp`) depict the
Brass Noir theme from the shipped Rust/Rune build (`v0.31.0`) running natively
on Linux (Wayland).

## Re-rendering in Blood (`shiv_ui`, `pkg/ui`)

Once Wave 3 (`blood/shiv_ui`) lands, render individual screens headlessly via
`--scene <name> --headless-render <png>` inside `nix develop`:

```sh
nix develop -c blood build shiv_ui.main -o target/shiv
nix develop -c ./target/shiv --scene settings-brass --headless-render /tmp/settings-brass.png
```

Update `docs/assets/shiv-*.webp` from Blood `shiv_ui` renders during Wave 4
once full visual parity is verified.

## CompLock Pack Studio

![Shiv CompLock Pack Studio](./assets/shiv-complock.webp)

## Mod Catalog

![Shiv Mod Catalog](./assets/shiv-browse.webp)

## Installed Mods

![Shiv Installed Mods](./assets/shiv-installed.webp)

## Mod Profiles

![Shiv Vault-backed Mod Profiles](./assets/shiv-profiles.webp)

## Profile Sharing (`mp1:` & `.modprofile.json`)

![Shiv Profile Share Modal](./assets/shiv-profiles-share.webp)

## Gameinfo.gi Editor

![Shiv Gameinfo.gi Editor](./assets/shiv-performance.webp)

## Crosshair Studio

![Shiv Crosshair Studio](./assets/shiv-crosshair.webp)

## Settings & Theme Picker

![Shiv Settings and Theme Picker](./assets/shiv-settings.webp)
