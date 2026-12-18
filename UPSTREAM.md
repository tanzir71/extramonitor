# Upstream Tracking

ExtraMonitor imports selected folders from [OpenDisplay](https://github.com/peetzweg/opendisplay) (`GPL-3.0-only`) onto the orphan branch `upstream` and merges them into `main`.

- **Pinned release:** 1.37.1
- **Pinned commit:** `3b92c3cc724319d5d02adad3eaf279dc9dc15003`
- **Imported paths:** `linux/`, `windows/`, `Android/`, `tools/android/`, `PROTOCOL.md`, `LICENSE`, `CHANGELOG.md`, `COMPATIBILITY.md`
- **Excluded paths:** OpenDisplay website, icons, screenshots, store metadata, iOS/Mac apps.

## Updating from Upstream

```powershell
git checkout upstream
# Copy the selected folders from a fresh checkout of OpenDisplay at the new tag/commit
git add -A
git commit -m "OpenDisplay <version> (<short-sha>), GPL-3.0, selected folders"
git push origin upstream
git checkout main
git merge upstream
```

Keep changes inside `linux/`, `windows/`, and `Android/.../(net|video|protocol)` minimal so future upstream merges stay clean.
