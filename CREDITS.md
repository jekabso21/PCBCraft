# Credits

This build uses none of the original game's own files.

The CADCraft logo (`assets/logo.png`, `assets/logo64.png` and the window icons
`assets/icon16/32/64.rgba`) is the person's own artwork, supplied by them for this app
(`attachments/picture-1.png`), cropped and given rounded corners by `tools/make_logo.py`.

Everything else you see is drawn in code: icons, symbols, footprints and 3D bodies.
Text uses the fonts already installed with Windows (Segoe UI and Consolas), which are read
from the system fonts folder at start-up and not copied into the project.

KiCad import reads the person's own KiCad project files at run time; nothing from KiCad is
copied into this project.

Built with Rust, macroquad and serde.
