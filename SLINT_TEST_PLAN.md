# Slint UI experiment — GC Launcher

## Purpose

This branch is an isolated visual/technical prototype. The existing egui implementation on `main` is the control group and must not be rewritten or destabilized here.

The first milestone is a high-fidelity recreation of the Content Manager **Drive > Quick Drive** screen. Functional Assetto Corsa integration is explicitly out of scope for this milestone; controls may be visual/demo state only. The prototype must be clearly identified as a visual test.

## Target runtime

- Device: POCO F7
- Android skin: HyperOS 4.0.3.0.XOLMIXM
- Emulator: GameHub 6.3.2
- Target viewport: 1600 × 739 (landscape)
- FEX: Fex_20261109
- Wine: wine10.6-arm64x-2
- DXVK: dxvk-2.3.1-arm64ec-async
- Turnip: turnip-v26.3.0-b12
- Translation setting in GameHub: Extremo

The UI should be authored against 1600 × 739 but must avoid hard-coded clipping when the host window reports a slightly different client size. Preserve the intended composition at the target viewport.

## Visual scope

Reference implementation: `gro-ove/actools`, `AcManager/Pages/Drive/QuickDrive.xaml` and the associated mode views.

Recreate the visible hierarchy and proportions of the Quick Drive page, including:
- Content Manager-style dark theme, typography, spacing, separators, borders and muted/active states.
- Car and track selection cards, with preview-image regions and their compact selectors.
- Time, weather, temperature, track-state and wind controls.
- Left information/assists column, including best-lap areas and compact options.
- Session-mode tab strip and mode-specific options area.
- Preset/share and primary drive action region.
- The page's relationship to the surrounding Drive navigation shell, where needed to make the screen composition accurate.

No unrelated CM pages, installer, content browser, or game-launch behavior should be implemented in this milestone.

## Portability constraints

The eventual launcher must remain a single portable Windows executable placed in the Assetto Corsa folder and launched directly. Do not introduce a .NET runtime, Steam dependency, external service, installer, or mandatory companion executable.

The prototype must measure whether Slint's selected renderer works through the exact GameHub/Wine/FEX stack above. A successful Windows CI build alone does not prove emulator compatibility.

## Decision gates

1. Visual structure can be reproduced accurately at 1600 × 739.
2. Text, controls, image regions and spacing remain stable at the target viewport.
3. The Windows x64 release build is self-contained to the intended portability standard.
4. The executable renders and remains usable in GameHub 6.3.2 on the stated device/configuration.
5. Performance and input behavior are acceptable.

Only after these gates are tested should Slint be compared against egui for the main project.

## Source and licensing notes

The actools repository is used as a reference for understanding the public Quick Drive layout and control hierarchy. Do not wholesale-copy source files, proprietary assets, icons, or branding into this project. Any reuse of source/assets must be checked against the upstream license and attribution requirements first.
