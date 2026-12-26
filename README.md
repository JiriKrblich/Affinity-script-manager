# Script Manager for Affinity

Organize, edit and run Affinity scripts on macOS, Windows and Linux. Version 2 is built with Rust and Tauri. You can manage your local library with Affinity closed.

![Script Manager for Affinity v2 showing My Scripts and the Aesthetic Colorizer details panel](readme/AffinityScriptManager_2.0.0_Overview.png)

**[Download version 2](https://github.com/JiriKrblich/Affinity-script-manager/releases)** · [Browse community scripts](https://github.com/JiriKrblich/Affinity-Community-Scripts) · [Report a bug](https://github.com/JiriKrblich/Affinity-script-manager/issues)

## Get started

1. **Install the app.** Choose the 2.x release for your computer. On macOS, drag the app from the DMG into Applications. On Windows, run the EXE. On Linux, make the AppImage executable. [Installation and upgrading from v1](docs/setup.md)
2. **Add a script.** Drop a `.js`, `.afscript` or `.afscripts` file onto the window, or download a script from **Community**. Open **My Scripts** to review it.
3. **Connect Affinity.** Start Affinity, enable its MCP server and check **Affinity Status** in Script Manager. Choose **Install** to add a script to Affinity’s Scripts panel or **Run** to execute it. Only run code you trust.

**Missing an installed script?** Affinity may expose only the first Scripts category over MCP. Check the other categories before reinstalling. [Troubleshooting](docs/setup.md#troubleshooting)

## Guides

| What you want to do | Guide |
| --- | --- |
| Import scripts, change folders, find updates or use an external editor | [User guide with screenshots](docs/user-guide.md) |
| Install, search, update or run scripts from the terminal | [Command line (`asm`)](docs/cli.md) |
| Add metadata, share a script or publish a Community repository | [Guide for script authors](docs/publishing.md) |
| Run the app from source, test it or build installers | [Development and builds](BUILDING.md) |

This project is not affiliated with Affinity or Canva. Affinity is a trademark of Canva.
