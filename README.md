# Mirror

Mirror your computer’s primary display on an iPad and use Apple Pencil directly in desktop apps. The desktop sender is a terminal app for Windows 10 version 1809 or later (x64) or macOS 13 and later. The iPad receiver requires iPadOS 16 or later. Install the 1.1 update on both devices together. The new two-way protocol requires matching versions.

## Install

1. Open **Actions → Build Mirror** on GitHub. Choose the latest successful run and download **Mirror-iPad-unsigned** plus the artifact for your computer.
2. Extract the iPad archive. Sign and install `Mirror.unsigned.ipa` with Sideloadly and your Apple ID, or use Xcode with your own development team. Follow any trust and Developer Mode prompts on the iPad.
3. On Windows, extract and open `mirror.exe`. For USB, install [Apple Devices](https://apps.microsoft.com/detail/9np83lwlpz9k) and confirm it can see your unlocked iPad.
4. On Mac, extract the artifact and its inner ZIP. In Terminal, run `./Mirror` from the extracted folder. In **System Settings → Privacy & Security**, allow screen recording for your terminal and enable **Accessibility** for Pencil control. Reopen the terminal after granting permission. The binary uses an ad hoc signature. macOS may require approval under Privacy & Security.

## Pair

Keep Mirror open in the foreground on the iPad. Choose a connection method, then follow the sender prompts.

| Connection | iPad | Computer |
| --- | --- | --- |
| Wi-Fi | Join the same LAN as the computer. Select Wi-Fi and allow local network access if prompted. | Enter the IPv4 address shown on the iPad. |
| USB cable | Connect a data cable, unlock the iPad, tap Trust if prompted and select USB cable. | Type `usb`. Connect one Apple mobile device at a time. |

Enter the six-digit code displayed on the iPad to allow screen sharing and Pencil control. Tap the video with two fingers to reveal **Disconnect**, or press Ctrl+C on the computer. After disconnecting, changing connection type, or a failed pairing attempt, use the new code and restart the sender.

For a Wi-Fi timeout, check for guest network client isolation and verify that the computer can reach TCP port 48321 on the iPad. For USB, confirm the iPad appears in Finder or Apple Devices. Wi-Fi can be off in USB mode. If your Mac asks for screen capture permission, grant it before entering the pairing code.

### Windows USB error 10061

This error at `127.0.0.1:27015` means Windows refused Mirror’s connection to the local Apple USB service. When you enter `usb`, Mirror checks the service before asking for the code. If needed, it tries to start the installed Apple Mobile Device Service or open Apple Devices and retries five times.

If the error persists, open [Apple Devices](https://apps.microsoft.com/detail/9np83lwlpz9k) and leave it running. Unlock the iPad, approve **Trust**, and verify that the iPad appears in the sidebar. If you have Apple Mobile Device Service in `services.msc`, follow [Apple’s restart instructions](https://support.apple.com/en-la/102347). Then reopen Mirror and type `usb`.

## Write in OneNote or another desktop app

Open OneNote on the computer’s primary display. In the **Draw** tab, select a pen and write on the mirrored page with Apple Pencil. The desktop application stores and edits your strokes. Fingers and palms never send pointer input.

Tap with two fingers on the iPad to switch modes, then tap **Done**.

- **Pen** sends position, pressure and tilt through Windows synthetic pen input or macOS tablet events. The Pencil model, desktop app and selected brush determine which properties affect the stroke.
- **Mouse** sends left clicks and drags. Use it with a desktop drawing tool if the app ignores tablet events. Mouse mode provides fixed-pressure drawing.
- **View only** suspends Pencil input while keeping the screen visible.

If strokes appear offset, check that the app is on the primary display. Reconnect after changing desktop display settings. If you see the desktop but cannot click on Mac, check Accessibility permission and reopen the terminal.

## Build from source

Use a current stable Rust toolchain. Run `cargo test --locked` to test the protocol with local sockets.

- **Windows x64** — Install the Rust MSVC toolchain and Visual Studio C++ Build Tools. Run `cargo build --locked --release --bin mirror`. The output is `target/release/mirror.exe`.
- **macOS** — With Apple Command Line Tools installed, run `bash scripts/mac.sh`. For a universal build, run `rustup target add aarch64-apple-darwin x86_64-apple-darwin` and `bash scripts/mac.sh --universal`. The output is `build/Mirror`.
- **iPad** — Install full Xcode and XcodeGen. Run `rustup target add aarch64-apple-ios` then `bash scripts/ipad.sh`. This builds the Rust static library, generates the device project, and packages `build/Mirror.unsigned.ipa`. For development signing, open the generated Mirror.xcodeproj and set your team and a unique bundle identifier. Rerun the script after Rust changes.

## How it works

ScreenCaptureKit on macOS and GDI on Windows capture the main display. The sender targets up to 24 JPEG frames per second and a maximum long edge of 1920 pixels. Bandwidth and frame rate vary with display content and network speed.

Rust handles socket I/O, SPAKE2 pairing, key confirmation, and ChaCha20-Poly1305 frame encryption. In Wi-Fi mode the iPad accepts a direct TCP connection. In USB mode it listens on loopback and the computer requests a tunnel through Apple's USB multiplexing service. The sender filters out wireless device entries. The SwiftUI receiver decodes images off the main thread and stops the session when it enters the background.
