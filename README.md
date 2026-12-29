# RustyEvents

**Windows already wrote down what went wrong. RustyEvents helps you find where.**

[**Download for Windows (ZIP)**](https://github.com/builtbyhector/RustyEvents/releases/download/v0.1.0-rc.2/RustyEvents-0.1.0-rc.2-windows-x64.zip) · [All releases](https://github.com/builtbyhector/RustyEvents/releases) · [Leer en español](README.es.md)

![RustyEvents showing the System log with statistics, a timeline and the details of a DistributedCOM warning](docs/images/rustyevents.png)

Windows keeps excellent records. It just spreads them over a thousand or so logs and leaves you to work out which one matters, usually while somebody asks if it is fixed yet.

RustyEvents is a local, read-only viewer for those logs. It is for system administrators, support technicians, developers, and anyone who has opened Event Viewer, seen a wall of red and quietly closed it again.

(Yes, the warning in the screenshot is DistributedCOM 10016. It is always DistributedCOM 10016.)

## What it does

- **Puts every log in one tree**, in the same places as in Event Viewer. Empty, disabled and restricted logs say so before you click.
- **Reads several logs at once.** Pick two, or all of them, and get a single list in date order.
- **Shows what happened nearby.** Choose an event and see the others within 1, 5 or 30 minutes, across the logs your account can read. [Some limits apply](#what-it-does-not-do). The culprit is often next door.
- **Groups repeated events.** The same error 1,289 times becomes one row that says 1,289.
- **Searches the messages**, by words, `"exact phrases"` or `prefix*`, with an optional index for each log.
- **Filters** by level, ID, source, computer and dates.
- **Draws a timeline** with the events by level. Drag over the busy part to look closer.
- **Follows events live**, for when "try it again now" is the plan.
- **Opens EVTX files**, including the ones a customer sends you with no further explanation.
- **Exports to CSV or JSON**, for the ticket, the spreadsheet or the colleague who wants proof.

The interface is in English and Spanish, with light and dark themes. Dates appear in your time zone or in UTC.

![Demo: statistics and grouped events in the System log, then a search for an update number in the Setup log](docs/images/demo.gif)

## Install and run

1. [Download the ZIP file](https://github.com/builtbyhector/RustyEvents/releases/download/v0.1.0-rc.2/RustyEvents-0.1.0-rc.2-windows-x64.zip).
2. Extract it wherever you like. There is no installer.
3. Open `rustyevents.exe`.

The executable is not signed, so Windows may show a warning. To check your download, run this in PowerShell and compare the result with the `.sha256` file of the release:

```powershell
Get-FileHash .\RustyEvents-0.1.0-rc.2-windows-x64.zip
```

You need 64-bit Windows 10 or 11 and a graphics driver with OpenGL support. So far it has only been tested on Windows 11. If you try it on Windows 10, please tell us how it goes.

## Finding your way around

RustyEvents opens the **System** log. From there:

- Choose another log in the tree, or **Global search** for all of them.
- Right-click an event to filter by its values or see what happened nearby.
- Type in **Search messages** to look inside the messages. The first time, select **Index** and let it work in the background.
- Open **Analysis** for statistics, groups and search indexes.

`F5` refreshes, `Ctrl+F` searches messages and `Ctrl+L` finds a log. The other shortcuts are in **Options**. The [Spanish guide](README.es.md) explains every feature in detail.

## What it does not do

- **Fix the problem.** It shows you where to look. The rest is still your job.
- **Change anything.** It never clears, enables or edits a log.
- **Ask for administrator rights.** Windows needs them for the **Security** log, so run RustyEvents as administrator if you want to read it. That session does not use indexes or saved preferences.
- **Search messages in Security and other restricted logs.** An index would be less protected than the log itself.
- **Translate events.** Their messages appear in the language of Windows, with all its poetry.

Some limits to know about in this release candidate:

- It uses about 80 MB of memory when idle.
- Nearby events come from the logs with events that your account can read. Restricted logs may be missing, and so may the analytic and debug logs that Windows refuses to read. For an event of an EVTX file, only the EVTX files you have open are searched.
- A filter with very few matches reads the whole log.
- Searching messages in an EVTX file does not use an index and can take several seconds.
- Windows may refuse to read analytic and debug logs.
- You can select events within one page, which holds up to 512. The live view keeps the latest 10,000.

The [full list](README.es.md#limitaciones-conocidas) is in the Spanish guide.

## Privacy

Event logs say a lot about a computer, so RustyEvents keeps them there. It has no telemetry, accounts or online services, and it does not connect to the internet. It stores two things in your Windows profile:

- **Preferences**, in `%LOCALAPPDATA%\WinTrace\preferences.txt`. They do not include searches, filters or file paths.
- **Search indexes**, in `%LOCALAPPDATA%\WinTrace\index`, only for the logs you choose. They contain the words of the messages and the main properties of each event, so treat them like the logs. You can delete them in **Analysis > Search indexes**.

WinTrace is the former name of the project. The folder keeps it so that nobody loses their settings over a rename.

## Build it yourself

You need stable Rust for `x86_64-pc-windows-msvc` and Visual Studio Build Tools with the C++ desktop workload and a Windows SDK.

```text
cargo run --release
cargo test
```

The tests read the event logs of your computer and do not change them. `scripts\package.ps1` creates the release ZIP. The technical documentation is in Spanish: [architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md), [roadmap](docs/ROADMAP.md) and [benchmarks](docs/BENCHMARKS.md).

## AI-assisted development

RustyEvents is developed with AI assistance. Claude Code wrote much of the code and documentation under the direction of the maintainer, and the commits credit it.

## License

[MIT](LICENSE). The release includes the licenses of the third-party software in the executable.
