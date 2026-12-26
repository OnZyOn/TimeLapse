# TimeLapse

[Česky](README.cs.md)

TimeLapse is an app for macOS and Windows for creating time-lapse videos from a folder of photos. It smooths short-term brightness fluctuations, corrects exposure jumps, lets you edit photos using keyframes, and merges bracketed exposures into HDR. Edits are saved in a `.timelapse` project. The original photos are left untouched.

![Flicker removal in TimeLapse showing the original and smoothed brightness curves](docs/obrazky/en/deflicker.png)

![Frame editing with a histogram and timeline](docs/obrazky/en/upravy.png)

## Installation

You need a Mac with Apple silicon and macOS 26 or later. Download the macOS ZIP from the TimeLapse releases, unzip it, and move `TimeLapse.app` to the Applications folder.

If macOS blocks the app on first launch because it isn't notarized, go to **System Settings → Privacy & Security → Open Anyway** and confirm. The button appears after you first try to open the app. Download the app from a release of a project you trust.

For 64-bit Windows, look under Assets in the TimeLapse 1.5.1 release on GitHub for the installer `TimeLapse-1.5.1-Windows-instalace.exe` and ZIP `TimeLapse-1.5.1-Windows.zip`. The build is unsigned, so SmartScreen may warn. ProRes is unavailable on Windows. Windows uses a different RAW decoder from macOS, so tones may differ slightly. On Windows, the app updates itself starting with version 1.3.0. If you have version 1.2.x, use the installer to upgrade to 1.5.1.

Starting with version 1.1.0, the app is available in Czech and English. In **Settings → Language**, keep **Same as macOS** (**Same as Windows** on Windows) or select **Čeština** or **English**.

## Your first time-lapse

1. In **Photos**, open a folder of photos and check the frame order and any loading errors. Save the project and keep the folder of originals.
2. **HDR** appears in the step bar only for grouped exposure brackets. Check the groups or use **Merge brackets…** in **Photos**.
3. In **Crop**, set the crop, aspect ratio, and rotation for the whole video.
4. In **Keyframes**, choose how many keyframes to use. The app spaces them across the sequence, and you can move their markers on the timeline.
5. In **Edit**, adjust the look of the keyframes by hand or with the Assistant.
6. In **Blend**, choose **Script** for evenly timed transitions or **AI** to adapt the timing to changes in light. If you have one keyframe, its edits apply to the whole sequence.
7. In **Flicker**, click **Remove flicker** and play back the result.
8. In **Stabilize**, choose a profile that matches the camera motion if the footage needs stabilization.
9. In **Export**, choose the resolution, frame rate, and format. For a first check, you can use Full HD and H.264.

Starting with version 1.1.0, you can choose **Start here** or **End here** from a frame's context menu. To skip a range in the frame table, click its first frame, Shift-click its last frame, and choose **Skip selected** from the context menu.

With at least two keyframes, use **Apply to all keyframes** in **Edit** to apply the current adjustments to each one. In **Looks**, use **Save current…** to save the current look for later use.

The editor has RGB curves and color grading wheels for shadows, midtones, highlights, and the whole image. It also has texture, sharpening radius and masking, color noise reduction, film grain, and vignette shape controls. Use **Auto** in **Light** for automatic light adjustments.

Use up to six gradient or ellipse masks per keyframe. You can limit each mask to a brightness range. Masks move between keyframes. Sensor dust removal applies across the whole sequence.

In **Export**, **Where it’s going** offers **Custom**, **YouTube**, **YouTube Shorts**, **Instagram Reels**, **Instagram post 4:5**, and **Instagram square**. Under **Rotation**, choose **No rotation**, **90° clockwise**, **180°**, or **90° counterclockwise**. Use **Crop position** for Shorts and the Instagram presets. The preview outlines the area that will be kept and darkens the area that will be cropped out.

In **Export**, turn on **Segment only** to export just a sample of up to five seconds starting at the current frame. The app keeps your Mac awake during long processing tasks. **Loop crossfade** turns the video into a seamless loop: the beginning fades in over the ending, so the seam is invisible. Set its length from 1 to 30 seconds.

## FullAuto

During import, select **FullAuto** and choose Claude, ChatGPT, or **Local AI**. The panel shows progress through each step. You can stop and resume the run, and completed edits are kept.

In **Before and after**, drag the divider and play back the sequence. **Next: export** opens the export settings. You start the export yourself.

## Removing flicker

The **Flicker** step measures brightness in the edited photos. It corrects exposure jumps and smooths short-term fluctuations. Higher **Sensitivity** also smooths slower changes in light. Drag points on the target curve to adjust it. Double-click a point to remove it.

Under **Brightness source**, use **Whole photo**, **Selected area**, or **Sky**. Drag in the preview to mark an area. Sky detection uses no neural network. Sky brightness is unavailable in forest shots with no visible sky or in downward-looking shots. If the app finds no sky, it measures the whole photo.

Under **Advanced**, you can mark a cut, a deliberate change in light, or an exposure jump the app missed.

## Stabilization

In **Stabilize**, choose **Tripod**, **Slider**, **Tripod in wind**, or **Drone**. **Tripod in wind** measures motion only from fixed parts of the scene, so branches, water, and clouds don’t affect it. If there are too few, it uses the **Tripod** calculation. **Slider** preserves smooth camera motion. **Drone** smooths the flight but stays close to the real path, so it doesn’t tilt the horizon and fills in only narrow edges. It also lets you enable **Fill in edges with AI** or **Straighten image**. If the drone turns sharply to a new view, the panel offers **Cut out the turn**. The cut part is red on the timeline, stays out of the export, and can be restored at any time. FullAuto cuts it automatically.

## Missing and damaged frames

If the camera skipped a shot, or a bird or headlights ruined one, the app creates a new frame from its neighbours. Right-click a frame on the timeline and choose **Mark as damaged and create a new one** or **Insert missing frame after this**. The app finds unreadable and damaged photos and gaps in the capture times by itself, and the Photos step offers to replace them. Originals never change, and you can restore a damaged frame at any time.

It works best for one to three frames in a row. Boats, people, and other things that move far between photos are taken whole from the closer photo, so they pause there for a moment. Created frames have a blue bar on the timeline.

## HDR

If your camera bracketed exposures, TimeLapse suggests groups of two to nine frames. Check that each group is complete and in the right order. The app aligns and merges the frames. Where there is motion, it uses the reference exposure. With **Middle only**, you can use just the middle exposure, as if you had taken a single shot, and switch back to merging at any time. You can process a single group separately and save it as TIFF or JPG. Merging JPGs is approximate because the camera has already adjusted the tones.

## Assistant

In **Edit**, the Assistant proposes changes only for the keyframes you are working on. In the manual workflow, review the proposal before applying it.

The assistant is optional. Choose Claude, ChatGPT, or Local AI. Signing in to Claude or ChatGPT opens the service’s official sign-in page through Claude Code or Codex, respectively. You can choose Google there. The official tool must be installed on your Mac, and the service requires an account with the appropriate subscription. TimeLapse never sees your password.

Local AI runs through Ollama on this Mac without an account. Photos stay on the Mac. The recommended model is `gemma4:e4b`, about 9.5 GB. It only changes basic sliders. Masks and color grading are outside its controls.

With Claude or ChatGPT, the service receives your prompt, information about the sequence, and the brightness curve. In the manual workflow, it can also receive reduced-size previews with metadata removed if you consent. The FullAuto import dialog indicates that reduced-size keyframe previews will be sent. The originals stay on your computer.

## Updates and limitations

The app checks public GitHub releases for updates at launch and every 24 hours. It verifies the downloaded package's checksum. On macOS, it also verifies the version, identifier, and signature. Unsaved work delays the restart.

RAW support depends on the camera and the macOS decoder. Available video resolutions and formats depend on your Mac's encoder. HDR is used for merging photos, and video is exported in Rec.709. The app does not include layers, titles, music, or optical-flow slow motion.

On macOS, export up to 8K with HEVC or ProRes. H.264 goes up to 7680 × 4320. For 16K, use ProRes. Enlarging adds no detail. For 16K, 16 GB of memory is recommended. A 16K ProRes frame takes about 60 to 75 MB, depending on the aspect ratio.

Projects saved with new features from version 1.4.0 or later cannot be opened in older versions.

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
| K | Add or remove the current photo as a keyframe |
| ⌘1 through ⌘9 | Go to a visible step, counting from the left |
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
