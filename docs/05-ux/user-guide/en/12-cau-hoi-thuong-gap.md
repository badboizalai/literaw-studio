---
title: Frequently asked questions
order: 12
keywords: [faq, errors, slow, gpu, raw, questions]
locale_status: draft
---
# Frequently asked questions

## General {#faq-chung}
**Does the app need internet access?** No. It runs entirely offline; connections are only used for updates, licence activation, or optionally downloading AI models.

**Where are edits saved? Is the original photo changed?** Edits are saved in a `.literaw.json` file next to the photo; the original is not changed.

**Can I use Lightroom presets?** Yes, import an `.xmp` file (see Presets & context).

**How do I switch to English?** Click VI | EN in the upper-right corner or press Ctrl+Alt+L.

**How do I turn off tooltips?** Settings > Show hints on hover.

**Does the skin look plastic?** Lower Smoothing Amount, increase Texture preservation, and use Natural mode.

**What is the difference between Vibrance and Saturation?** Vibrance prioritizes muted colours and affects skin less; Saturation increases all colours evenly.

**Why does a photo look different on my phone and computer?** Displays differ and may not be calibrated; export to sRGB and check with Soft proof.

## Problems {#faq-loi}
| Symptom | What to try |
|---|---|
| Cannot open a RAW file from a new camera | Update the app or convert the file to DNG |
| The app is slow | Enable the GPU (update its driver), lower preview quality, or close some photos |
| GPU not found | Install a newer driver; the app can still run on the CPU |
| AI mask is inaccurate | Refine it with the Add/Subtract brush |
| AI feature is disabled | Download the AI model in Settings |
| Export failed | Check write permissions and available disk space |
| Printed colour differs from the screen | Use Soft proof and the print shop’s printer profile |
| Edits are missing | Check that the `.literaw.json` file is still next to the photo |
If the problem persists, open **Help > Send a bug report** (optional).

## Checking signatures and SmartScreen warnings {#smartscreen}

Every LiteRAW Studio build distributed to users, including closed beta builds, must be digitally signed. Before opening the installer, right-click the file, choose **Properties → Digital Signatures**, and open the signature details to confirm that the signature is valid and matches the published publisher name. If the release channel provides a SHA-256 checksum, compare it with the checksum of your download.

If SmartScreen warns you, the signature is missing or invalid, or the checksum differs, stop installing and contact the support channel that provided the installer.

## Replacing the LibRaw library {#thay-thu-vien-libraw}
LiteRAW Studio dynamically links **LibRaw** under the **LGPL-2.1-only** license. You may build your own ABI-compatible version of LibRaw and replace `libraw.dll` in the application installation directory. The corresponding source offer, build configuration, and step-by-step instructions are included in `licenses/LibRaw/` and in **Help > Open-source licenses**.

## Privacy {#quyen-rieng-tu}
Your photos never leave your computer. All crash reporting options are **off by default**. Reports are only sent when you enable them in **Settings > Privacy** and click **Send** for a specific incident. Turning the option off or enabling offline mode (Air-gapped) stops sending immediately and prevents any connection to the crash server.

Crash report processing follows Vietnam Personal Data Protection Law **91/2025/QH15** and Decree **356/2025/ND-CP**. Reports you choose to send are processed via **Sentry**, may be stored on servers outside Vietnam, and are retained for **90 days**.

## Data sent {#du-lieu-gui-di}
Open **Settings > Privacy > Data transparency** to inspect the exact JSON bytes that would be sent before clicking Send (available even while crash reporting is off):
- **Sent when enabled and you click Send:** app version, OS, CPU, RAM tier, GPU name and driver, language, error code, redacted stack trace, and 50 redacted log lines; a minidump is attached only if you tick it separately after reading the warning.
- **Sent automatically when enabled:** whether the previous session exited normally or crashed, with app version and no identifier.
- **Never sent:** photos, thumbnails, face data, file names, file paths, GPS/EXIF, serial numbers, your name or email, licence keys, edit slider values, or custom preset names.

## Delete my data {#xoa-du-lieu}
In **Settings > Privacy**, click **Delete my data** to remove all local crash reports (JSON and minidumps) on your PC without changing your consent choices. The screen also lists any previously sent `event_id` values with contact instructions if you want to request server-side deletion.
