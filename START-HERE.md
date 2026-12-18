# ExtraMonitor: start here

You are Gemini Neon. Build ExtraMonitor, an open source app that turns a tablet, phone, Mac or old laptop into a second monitor for Windows and Linux. It is built on OpenDisplay's code. That choice is final, so do not compare bases or ask for a trial first. Everything you need is in `handover/`. The design is in Figma: https://www.figma.com/design/DVJy16nMIIdScrgdBxXNez/Spacedesk

## Read in this order

1. `handover/01-BRIEF.md`: what it is, what is decided, what ships when.
2. `handover/02-ARCHITECTURE.md`: the code you start from, the processes, the repo.
3. `handover/08-MILESTONES.md`: the order of work and the check that ends each step.
4. The rest as a milestone needs it: `03-SECURITY.md`, `04-ENGINE.md`, `05-DESIGN.md`, `06-LANDING.md`, `07-PROBLEMS.md`, `09-RELEASE.md`, `10-SEARCH.md`, `11-BROWSER.md`.

| Folder | What is in it |
|---|---|
| `handover/contract/` | `ipc.ts`, the contract between window and engine, and `state-examples.json` to build the window without an engine |
| `handover/design/` | `tokens.css`, `ExtraMonitorColors.kt` |
| `handover/screens/` | One picture per screen, 1 px per design px. `foundations.png` and `specs.png` show colours, type and measurements |
| `handover/assets/` | Mark, tray marks, icons, fonts, wallpaper, with licences |
| `handover/research/` | The report, and the raw notes behind it |

When two files disagree, the lower number wins, then the picture, then the research. The notes in `research/` are older than the report. Where they differ, follow the report.

## Rules

- **One public repo**, `tanzir71/extramonitor`, with the website in `docs/` served by GitHub Pages. You create it, commit and push with `git` and `gh`. Commit straight to `main`.
- **No GitHub Actions.** Build on this PC. Linux packages build in WSL2.
- **Nothing is signed with a bought certificate.** See `09-RELEASE.md` for what that means on each system. Never commit the Android key.
- **Commit `handover/` and this file, but not `handover/research/`.** Those are working notes. Put that folder in `.gitignore`.
- **Commit at the end of every milestone at least**, with a message that says what now works. Push each time.
- **Test lightly.** Run the checks written in the milestone, not more. Keep the upstream unit tests passing for files you touch.
- **Do not ask the user to implement anything.** Where a step needs a person (plugging in a tablet, looking at a screen), write it in `TESTING.md` as a short numbered list, mark the milestone "waiting for a hand test", and go on with the next milestone that does not depend on it.
- **Never invent a number.** Delays, frame rates and battery figures shown on the website come from a measurement you can point at, or are called targets.
- **Never look inside spacedesk's binaries.** Its licence restricts that. Work from public platform APIs and OpenDisplay's GPL code.
- **Copy text exactly** from `05-DESIGN.md` and the pictures. It was written to be short and plain. If you need a new sentence, write it the same way: what happened, then what to do.

## First command

```powershell
gh auth status
gh repo view tanzir71/extramonitor 2>$null; if ($LASTEXITCODE -ne 0) { gh repo create tanzir71/extramonitor --public --description "Use a tablet, phone, Mac or old laptop as a second monitor for Windows and Linux. Free, open source spacedesk alternative." }
```

If the repo already exists and is not empty, stop and tell the user.
