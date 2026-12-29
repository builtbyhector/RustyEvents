# RustyEvents

A local viewer for Windows event logs. Browse every log on your PC, search several at once, open EVTX files and see what happened around an event.

[Español](README.es.md) · [License: MIT](LICENSE)

![RustyEvents showing the System log with statistics, a timeline and the details of one event](docs/images/rustyevents.png)

RustyEvents is for anyone who reads event logs to find out why something failed: system administrators, support technicians, developers and curious Windows users. It only reads. It never changes a log or its settings.

## Features

- **Every log in one tree.** The same hierarchy as Windows Event Viewer, with the state of each log. Empty, disabled and restricted logs say so.
- **Several logs in one list.** Select two logs or all of them. Events are merged by date.
- **Message search.** An optional index per log finds words, `"exact phrases"` and `prefix*` in event messages.
- **Filters.** Level, ID, source, computer and dates.
- **Statistics and timeline.** Events by level and over time. Drag over the timeline to narrow the dates.
- **Repeated events, grouped.** See how often each one happened, and when it first and last did.
- **Nearby events.** Everything that happened 1, 5 or 30 minutes around an event, in every log.
- **Live view.** New events appear as Windows writes them, with your filters applied.
- **EVTX files.** Open logs from other computers with the same tools.
- **Export to CSV or JSON.** All the results or only the events you select, with their messages.

The interface is available in English and Spanish, with light and dark themes. Dates use the time zone of Windows or UTC.

![Searching the Setup log for messages that mention an update](docs/images/demo.gif)

## Download

There is no public release yet. When there is one, it will be on the releases page of this repository, as a ZIP file and its SHA-256.

1. Extract the ZIP file. There is no installer.
2. Run `rustyevents.exe`.

The executable is not signed, so Windows may show a warning the first time. You can check the file you downloaded in PowerShell and compare the result with the published SHA-256:

```powershell
Get-FileHash .\RustyEvents-0.1.0-rc.2-windows-x64.zip
```

### Requirements

- Windows 10 or 11, 64-bit. Development and testing have been done on Windows 11 only.
- A graphics driver with OpenGL support.

## First steps

1. RustyEvents opens the **System** log. Choose another one in the tree, or **Global search** for all of them.
2. Use **Filter** to narrow the list, or right-click an event to filter by its values.
3. To search messages, type in **Search messages** and select **Index** the first time. Indexing runs in the background.
4. Select an event to read its message, all its fields or its XML.
5. **Analysis** contains the statistics, grouping, nearby events and search indexes.

Event messages appear in the language of Windows. Press `F5` to refresh, `Ctrl+F` to search messages and `Ctrl+L` to find a log. **Options** lists the other shortcuts.

The Windows **Security** log needs administrator rights. RustyEvents never asks for them. If you run it as administrator, it does not use indexes or saved preferences in that session. The [Spanish guide](README.es.md) covers every feature in more detail.

## Privacy

RustyEvents has no telemetry, accounts or online services, and it does not connect to the internet. It keeps two things in your Windows profile:

- **Preferences**, in `%LOCALAPPDATA%\WinTrace\preferences.txt`. Searches, filters and file paths are not saved.
- **Search indexes**, in `%LOCALAPPDATA%\WinTrace\index`, only for the logs you choose. They contain the words of the messages and the main properties of each event, so treat them like the logs themselves. You can delete them in **Analysis > Search indexes**. Security and other restricted logs are never indexed.

The folder keeps the former name of the project, WinTrace, so that existing preferences and indexes still work.

## Known limitations

- It uses about 80 MB of memory when idle, mostly because of the OpenGL driver.
- Restricted logs cannot be searched by message.
- Windows may refuse to read analytic and debug logs.
- A filter with very few matches reads the whole log.
- Searching messages in an EVTX file does not use an index and can take several seconds.
- Selection covers one page of up to 512 events. The live view keeps the latest 10,000.

This is a release candidate. The [Spanish guide](README.es.md#limitaciones-conocidas) has the full list.

## Build from source

You need stable Rust for `x86_64-pc-windows-msvc` and Visual Studio Build Tools with the C++ desktop workload and a Windows SDK.

```text
cargo run --release
cargo test
```

`scripts\package.ps1` creates the ZIP for a release. The tests read the event logs of your computer and do not change them.

The technical documentation is in Spanish: [architecture](docs/ARCHITECTURE.md), [decisions](docs/DECISIONS.md), [roadmap](docs/ROADMAP.md) and [benchmarks](docs/BENCHMARKS.md), with the conditions and limits of each measurement.

## AI-assisted development

RustyEvents is developed with AI assistance. Claude Code wrote much of the code and documentation under the direction of the maintainer, and the commits credit it.

## License

[MIT](LICENSE). The release package includes the licenses of the third-party software in the executable.
