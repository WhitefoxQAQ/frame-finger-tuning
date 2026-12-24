# Linux x64 testing · 1.1.2

This branch builds on [SpeedyGwen’s Linux port in PR #15](https://github.com/WhitefoxQAQ/frame-finger-tuning/pull/15). The desktop app, sync receiver and SteamVR driver run on a Linux x86-64 PC. Windows and Linux embed the same Steam Frame ARM64 archive from each build.

## Updating to 1.1.2

Download the latest successful build from the Linux branch and run the new executable. Use **Upgrade** to update both the headset and PC. Calibration and existing smoothing settings are retained. Confirm the headset SteamVR restart after saving your game. If SteamVR blocked this driver, the installer attempts to restore just this driver once and checks that the panel and driver keep updating. A failed startup check triggers rollback.

In **Fine tuning**, the trigger and bumper each have a deadzone and a full-touch threshold. Enable **Deadzone + Max** for calibrated spread. Trigger and grip travel lock the corresponding finger at full curl at 20% and release it at 15%. Smoothing now spans 0–200%, starting at 75% for new installations.

## Desktop requirements

For X11, install the XKB X11 runtime as well as OpenGL. On Ubuntu, use `sudo apt install libxkbcommon-x11-0 libgl1 libegl1 fonts-noto-cjk`. On Arch, install `libxkbcommon-x11`, `libglvnd` and `noto-fonts-cjk`. The CJK fonts provide Chinese and Japanese labels. English is the Linux default on first launch unless a Chinese or Japanese locale is selected.

## Try the test build

1. Start SteamVR once on the PC to create its configuration. Close it before installing if possible. The test build targets native Steam and SteamVR on a glibc desktop with X11 or Wayland. Flatpak and other sandboxed installations have not been verified.
2. Sign in to GitHub and open a successful [Linux branch build](https://github.com/WhitefoxQAQ/frame-finger-tuning/actions/workflows/build.yml?query=branch%3Alinux). Download **FrameFingerTuning-Linux-x64** and unzip it. In the extracted folder, run the following commands.

   ```sh
   sha256sum -c *-SHA256SUMS.txt
   tar -xzf FrameFingerTuning-*-Linux-x64-test.tar.gz
   ./FrameFingerTuning
   ```

3. Enable SSH on the headset using [Valve’s setup guide](https://partner.steamgames.com/doc/steamhardware/steamframe/setup). Enter its IP and password, then select **Install** or **Upgrade**. Check the SSH fingerprint in the app before accepting. Confirm the headset SteamVR restart when ready. If PC SteamVR was running during installation, restart it once.
4. Connect Steam Link, wake both controllers and check the left and right submission rates. Calibrate in the headset. If tracking stops, open **Activity log** and check for input conflicts. Remove private information before sharing logs.

## Login and pairing

**Save login** is optional. On Linux it uses `/usr/bin/secret-tool` and a running Secret Service keyring. Install `libsecret-tools` on Ubuntu or `libsecret` on Arch if needed. A failed save leaves the current SSH session usable. No SSH password is written to a local JSON file. If you tested an earlier Linux port, remove its old credential JSON files yourself after checking their contents. This build does not import them.

The separate sync pairing file `peer.bin` uses owner-only permissions (0600) in `$XDG_DATA_HOME/FrameCurlLink` or `~/.local/share/FrameCurlLink`. Keep that directory private. SteamVR paths come from `$XDG_CONFIG_HOME/openvr/openvrpaths.vrpath` or `~/.config/openvr/openvrpaths.vrpath`. Use **Uninstall** to remove both drivers and unpair. Removing just the PC driver keeps the pairing.

## Build from source

Use Rust 1.100.0, a C/C++ toolchain, pkg-config, X11, Wayland, EGL and OpenGL development libraries. Download the `headset-arm64` artifact from the same commit, or build it with `scripts/build-headset.sh` on Linux ARM64. Run `sh scripts/build-linux.sh /path/to/FrameFingerTuning-ARM64.tar.gz`. The executable is `build/linux/target/release/FrameFingerTuning`. Its `--check` output should match the size and SHA-256 of the supplied archive.

The public workflow tests a disposable keyring and renders the SSH and SteamVR recovery prompts in English, Chinese and Japanese under Xvfb. Hardware checks still require SteamVR and a headset. Please report the distribution, desktop session, and whether the problem occurs during setup, automatic connection or tracking.
