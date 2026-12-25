# TimeLapse

[Česky](README.cs.md)

TimeLapse is an app for macOS and Windows for creating time-lapse videos from a folder of photos. It smooths short-term brightness fluctuations, corrects exposure jumps, lets you edit photos using reference photos, and merges bracketed exposures into HDR. Edits are saved in a `.timelapse` project. The original photos are left untouched.

![Flicker removal in TimeLapse showing the original and smoothed brightness curves](docs/obrazky/en/deflicker.png)

![Frame editing with a histogram and timeline](docs/obrazky/en/upravy.png)

## Installation

You need a Mac with Apple silicon and macOS 26 or later. Download the macOS ZIP from the TimeLapse releases, unzip it, and move `TimeLapse.app` to the Applications folder.

If macOS blocks the app on first launch because it isn't notarized, go to **System Settings → Privacy & Security → Open Anyway** and confirm. The button appears after you first try to open the app. Download the app from a release of a project you trust.

For 64-bit Windows, look under Assets in the TimeLapse 1.3.1 release on GitHub for the installer `TimeLapse-1.3.1-Windows-instalace.exe` and ZIP `TimeLapse-1.3.1-Windows.zip`. The build is unsigned, so SmartScreen may warn. ProRes is unavailable on Windows. Windows uses a different RAW decoder from macOS, so tones may differ slightly. On Windows, versions 1.2.0 and 1.2.1 can’t update themselves. Install 1.3.1 with the installer.

Starting with version 1.1.0, the app is available in Czech and English. In **Settings → Language**, keep **Same as macOS** (**Same as Windows** on Windows) or select **Čeština** or **English**.

## Your first time-lapse

1. In **Photos**, open a folder of photos. Check the frame order and look for any loading errors.
2. Save the project. Keep the folder of original photos that the project references.
3. If you shot bracketed exposures, check how they are grouped in **HDR**. **HDR** appears in the step bar for grouped brackets. You can also open it with **Merge brackets…** in **Photos**.
4. In **Edit**, adjust the look and add reference photos as needed. TimeLapse smoothly interpolates the settings between reference photos.
5. In **Flicker**, click **Remove flicker**. Under **Advanced**, check for exposure jumps, and compare the original, target, and corrected curves. Play back the result.
6. In **Export**, choose the resolution, frame rate, and format. For a first check, you can use Full HD and H.264. Depending on your Mac's capabilities, HEVC, ProRes, and JPG or TIFF image sequences are also available. If flicker removal is on for a sequence with more than one frame and the result is missing or stale, **Remove flicker and export** removes flicker before starting the export.

Starting with version 1.1.0, you can choose **Start here** or **End here** from a frame's context menu. To skip a range in the frame table, click its first frame, Shift-click its last frame, and choose **Skip selected** from the context menu.

With at least two reference photos, use **Apply to all references** in **Edit** to apply the current adjustments to each one. In **Looks**, use **Save current…** to save the current look for later use.

Starting with version 1.2.0, you can edit a sequence using reference photos as in LRTimelapse. In the filmstrip or frame table, Command-click to select one or more photos. Shift-click to select a range. Right-click and choose **Mark as references**, then edit the reference photos by hand or with AI. Edits blend smoothly between reference photos automatically.

The editor has RGB curves and color grading wheels for shadows, midtones, highlights, and the whole image. It also has texture, sharpening radius and masking, color noise reduction, film grain, and vignette shape controls. Use **Auto** in **Light** for automatic light adjustments.

Use up to six gradient or ellipse masks per reference photo. You can limit each mask to a brightness range. Masks move between reference photos. Sensor dust removal applies across the whole sequence.

In **Edit**, open **Stabilization** below **Reference photos** and choose **Stabilize shaky footage**. The app detects whether the camera was still or moving, and you can switch the mode yourself. TimeLapse measures how the camera moved between photos and corrects rotation, drift, scale, perspective, and lens distortion for the whole sequence. The app checks the result, repairs faulty measurements, and shows how much the shake dropped. If the shot is already steady and stabilization would make it worse, the app leaves stabilization off. **Fill in edges** keeps the whole picture without zooming in. The app fills missing edges from neighboring frames where it can. Its own small network learns from the shot on this computer and fills the rest. Nothing is downloaded or sent for edge filling. The same works for a tripod nudged by wind or a slider move: the steady motion stays and only the shake goes. Objects very close to a moving drone can still shift against the background, because they are seen from a different place.

In **Export**, **Where it’s going** offers **Custom**, **YouTube**, **YouTube Shorts**, **Instagram Reels**, **Instagram post 4:5**, and **Instagram square**. Under **Rotation**, choose **No rotation**, **90° clockwise**, **180°**, or **90° counterclockwise**. Use **Crop position** for Shorts and the Instagram presets. The preview outlines the area that will be kept and darkens the area that will be cropped out.

In **Export**, turn on **Segment only** to export just a sample of up to five seconds starting at the current frame. The app keeps your Mac awake during long processing tasks.

## Removing flicker

Flicker removal measures brightness changes between frames. It first corrects exposure jumps separately, then smooths the remaining fluctuations in the adjusted image. Gradual changes in light, such as a sunset, should remain visible.

- **Metering areas.** Choose a part of the scene with visible detail and little movement from people, cars, or clouds. Avoid clipped highlights and near-black areas.
- **Smoothness.** Start at 30 frames. Higher values smooth slower fluctuations and may also suppress real changes in light.
- **Exposure jumps.** EXIF data helps find possible jumps, and the image determines their actual size. If there is no EXIF data, mark visible jumps manually.
- **Segments and cuts.** Mark deliberate lighting changes and cuts where measurements should stay within each shot. Watch for warnings about clipped highlights and frames with uncertain measurements.

## Missing and damaged frames

If the camera skipped a shot, or a bird or headlights ruined one, the app creates a new frame from its neighbours. Right-click a frame on the timeline and choose **Mark as damaged and create a new one** or **Insert missing frame after this**. The Photos step points out unreadable photos and gaps in the capture times. Originals never change, and you can restore a damaged frame at any time.

It works best for one to three frames in a row. Boats, people, and other things that move far between photos are taken whole from the closer photo, so they pause there for a moment. Created frames have a blue bar on the timeline.

## HDR

If your camera bracketed exposures, TimeLapse suggests groups of two to nine frames. Check that each group is complete and in the right order. The app aligns and merges the frames. Where there is motion, it uses the reference exposure. With **Middle only**, you can use just the middle exposure, as if you had taken a single shot, and switch back to merging at any time. You can process a single group separately and save it as TIFF or JPG. Merging JPGs is approximate because the camera has already adjusted the tones.

## Assistant

The assistant is optional. Choose Claude, ChatGPT, or Local AI. Signing in to Claude or ChatGPT opens the service’s official sign-in page through Claude Code or Codex, respectively. You can choose Google there. The official tool must be installed on your Mac, and the service requires an account with the appropriate subscription. TimeLapse never sees your password.

Local AI runs through Ollama on this Mac without an account. Photos stay on the Mac. The recommended model is `gemma4:e4b`, about 9.5 GB. It only changes basic sliders. Masks and color grading are outside its controls.

For Claude and ChatGPT, the service receives your prompt, information about the sequence, and the brightness curve. With your consent, it also receives a few reduced-size previews with metadata removed. The originals stay on your Mac. You can review the proposed edits before confirming them and start the export manually.

## Updates and limitations

The app checks public GitHub releases for updates at launch and every 24 hours. It verifies the downloaded package's checksum. On macOS, it also verifies the version, identifier, and signature. Unsaved work delays the restart.

RAW support depends on the camera and the macOS decoder. Available video resolutions and formats depend on your Mac's encoder. HDR is used for merging photos, and video is exported in Rec.709. The app does not include layers, titles, music, or optical-flow slow motion.

On macOS, export up to 8K with HEVC or ProRes. H.264 goes up to 7680 × 4320. For 16K, use ProRes. Enlarging adds no detail. For 16K, 16 GB of memory is recommended. A 16K ProRes frame takes about 60 to 75 MB, depending on the aspect ratio.

Projects that use the new features cannot be opened in 1.1. Projects that use only 1.1 features still open there.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| ⌘N | Create a project from photos |
| ⌘O | Open a project |
| ⌘S | Save the project |
| ⇧⌘S | Save the project as |
| ⌘Z | Undo |
| ⇧⌘Z | Redo |
| Space | Play or pause |
| ← / → | Previous or next frame |
| K | Make this a reference photo or remove it as a reference |
| ⌘1 through ⌘5 | Go to a workflow step |
| ⌘E | Export |
| B | Toggle the before and after views |
| ? | Show all shortcuts |

## Building from source

On a Mac with Apple silicon and macOS 26, you need the Xcode Command Line Tools, Python 3, and Rust with Cargo, rustfmt, and Clippy. Run these commands from the project root.

```sh
cargo fetch --locked
scripts/zkontroluj.sh
scripts/sestav.sh
```

The app and ZIP are created in `dist/`. The script prints the archive's SHA-256 checksum. By default, the app is signed locally with an ad hoc signature. Set `TIMELAPSE_SIGN_ID` to sign with your own certificate. Run `scripts/licence.sh` to regenerate the list of dependencies.
