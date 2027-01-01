# CAD Import

A plugin for [Mendy CAD](https://github.com/mendylivium/MendyCAD) that opens files of other CAD
programs: SolidWorks, Inventor, Fusion, Parasolid, FreeCAD, SolidCraft, MitCad and more.

The plugin does not read them itself. It runs a free program on your computer that can, and hands
over the STEP file it wrote. What opens is the solid, without its feature tree.

## Install

1. Download [MitCad](https://github.com/mitcad/Mitcad/releases) 0.99 or newer. The portable ZIP is enough.
2. Download the ZIP for your system from the [releases](../../releases/latest).
3. In Mendy CAD (0.22.1 or newer): **Tools > Options > Plugins > Install from File...**
4. Tell the plugin where MitCad is, if it is not on the PATH or in the usual folder (see below).

Then open the file with **File > Open**.

## What it opens

| File | Program | Tested with real files |
| --- | --- | --- |
| `.sldprt` | `mitcad-cli` 0.99 | Yes, 58 |
| `.sldasm` | `mitcad-cli` 0.99 | Yes, 2. The parts must be in the same folder |
| `.ipt` | `mitcad-cli` 0.99 | Yes, 3 |
| `.x_t` | `mitcad-cli` 0.99 | Yes, 3 |
| `.f3d` | `mitcad-cli` 0.99 | Yes, 3 |
| `.fcstd` | `mitcad-cli` | Yes, 2 |
| `.sc`, `.solidcraft` | `solidcraft-cli`, else `mitcad-cli` | Yes, 7 |
| `.mitcad` | `mitcad-cli` | Yes, 7 |
| `.iam`, `.x_b`, `.par`, `.3dm` | `mitcad-cli` 0.99 | Not yet |

The 11 SolidWorks parts of the [NIST test models](https://www.nist.gov/ctl/smart-connected-systems-division/smart-connected-manufacturing-systems-group/mbe-pmi-0)
were compared with the STEP files NIST gives for them: one differs by 0.16 % in volume, the other ten
by less than 0.01 %. Check the sizes of a part before you make something with it.

If a part of an assembly is not found, the message says **NOT COMPLETE** and names it. Big files with
many small faces can take some minutes; after 300 seconds the plugin stops (`timeout_s`).

## Where the programs are

A program is looked for on the PATH and in the usual folders. If it is elsewhere, put a
`converters.json` in the plugin's folder for your own files, `plugin-files/cad-import/`, beside
Mendy CAD's `plugins` folder (Windows: `%APPDATA%\Mendy CAD\plugin-files\cad-import\`):

```json
{ "programs": { "mitcad": "C:/Tools/mitcad-*/bin/mitcad-cli.exe" } }
```

A `*` takes the highest version there is, so a new version is used as soon as it is unpacked beside
the old one. Your file goes over the plugin's, key by key, and updates leave it alone. A new kind of
converter, or a command that changed, is a change of this file too, not of the plugin.

## Build

`cargo test --release`, then `cargo build --release`. The tests need `sh` (Git for Windows has it).

MIT licence. Not connected with the makers of the programs named here.
