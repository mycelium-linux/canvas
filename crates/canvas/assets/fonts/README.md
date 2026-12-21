# Bundled desktop fonts

`Roboto-Regular.ttf`, `Roboto-Medium.ttf`, and `Roboto-Bold.ttf` are the
Roboto faces shipped in the Android 28 SDK (`platforms/android-28/data/fonts`).
They are licensed under the Apache License, Version 2.0.

macOS otherwise resolves `iced::Font::DEFAULT` to San Francisco, while the
Android shell uses Roboto (`sans-serif` / `sans-serif-medium`). Bundling the
same family and making it the Iced default font keeps the DockCanvas desktop
shell and the FireTV/APK shell on one typographic system.
