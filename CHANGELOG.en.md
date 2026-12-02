# Changelog

[한국어](CHANGELOG.md) | **English**

This project follows [Semantic Versioning](https://semver.org/).

## [0.20.0] - 2026-12-02

- **Remove unused** at the top of the media panel, and **Remove unused media** in its context menu, remove every media item not used on the timeline from the list. Source files stay on disk and the action can be undone.
- The MP4 export dialog adds presets. Original high quality, 1080p standard, 720p light, Up to 100 MB, and 480p smallest are built in, and you can save the current settings under a name or delete your own presets. Resolutions follow the short side, so presets fit any canvas aspect ratio. The last preset used is selected the next time you export.

## [0.19.0] - 2026-12-02

- The previous and next clip point controls below the canvas navigate across all tracks, including clip start and last frames and morph start and end points.
- Playback preloads media for adjacent clips at hard cuts. If loading takes longer, playback holds the preceding frame and resumes from the first frame of the next clip.
- MP4 exports with a maximum file size save the first result within the limit. If the first file exceeds the limit, CapStudio recompresses its video and copies the AAC audio unchanged.

## [0.18.0] - 2026-12-01

- Add No audio to the Audio (AAC) list in the Export MP4 dialog. It writes an MP4 without an audio track, and a file size limit then goes entirely to the video.

## [0.17.0] - 2026-12-01

- Expand clip transitions from 7 to 48. The 41 new kinds, such as Split, Reveal, Random Bars, Cover, Uncover, Checkerboard, Blinds, Clock, Ripple, Honeycomb, Glitter, Cube, Doors, Flip, and Ferris Wheel, are grouped as Subtle, Exciting, and Dynamic content in the Transitions tab. Random picks one transition when applied.
- Add effect options (direction, shape, and more) to transition settings. Wipe and Push take several directions, Shape offers circle, diamond, plus, in, and out, and Zoom adds out and rotate.
- The preview and MP4 export share one transition definition. Transitions that split a clip into pieces (Doors, Window, Page Curl, Origami) show only the outlines of the pieces in the preview.

## [0.16.3] - 2026-11-30

- Import media without waiting for the whole-source waveform. Large or cloud-only files now appear right away, and the waveform is built afterwards for the timeline and audio cards.
- Stop leftover FFmpeg jobs (waveforms, previews, exports) when the app quits.

## [0.16.2] - 2026-11-29

- Nudge selected canvas objects with arrow keys by `1 px` (`10 px` with `Shift`, supporting multi-selection, keyframes, Morph, and undo). When focus is outside the canvas, left and right arrows keep stepping one frame.
- Snap canvas move, resize, and crop drags to the edges and centers of other visible objects on the current frame in addition to the snap grid (hold `Alt` to temporarily disable).
- Visually highlight tracks and clips with an active Layer Mask (track header accent and mask icon badge, track row tint, and clip mode badge).
- Fix the seam between a callout's body and tail, and add a draggable tail tip handle to point the callout tail in any direction.

## [0.16.1] - 2026-11-29

- Snap crop handles (left, right, top, and bottom) in the program monitor to the active canvas snap grid (`2×2` to `5×5`, including the center line) and show snap guides (hold `Alt` to temporarily disable).

## [0.16.0] - 2026-11-29

- Add selectable `2×2`, `3×3`, `4×4`, and `5×5` canvas snap grids in the program monitor (keeping the center line in odd grids), with a toggleable dashed grid overlay whose state is remembered.
- Support multi-selecting canvas objects with `Shift`+click or `Ctrl/Cmd`+click and add an alignment toolbar for left, horizontal center, right, top, vertical middle, and bottom alignment (2+ objects) plus equal horizontal and vertical spacing (3+ objects).
- Add drag-to-replace on the timeline: drop media from the library or another timeline clip onto an existing clip to choose replace from start, replace from end, or ripple replace at full length, with an option to keep existing transforms, transitions, and effects.
- Add **Layer Mask** to the Effects tab and Clip Properties. Upper-track video, image, and shape clips mask lower tracks using Alpha, Alpha invert, Luminosity, or Luminosity invert modes, working with position, scale, rotation, and morph animations in both preview and MP4 exports.

## [0.15.0] - 2026-11-29

- Saving a project now copies the video, images, and audio it uses into the project folder's `media` subfolder and records relative paths. Move the folder or copy it to another computer (including between Windows and macOS) and it still opens. Projects from earlier versions collect their media the next time you save.

## [0.14.0] - 2026-11-29

- Add a **Pan** button to the program monitor so moving objects and moving the view are separate. With Pan on, dragging moves the whole canvas view and leaves objects in place. With Pan off, dragging only selects and moves objects; the middle button and the wheel still move the view at any time.

## [0.13.0] - 2026-11-29

- Select multiple timeline clips. `Ctrl/Cmd`+click adds or removes a clip, `Shift`+click selects a range, dragging across an empty part of a track selects the clips it touches (`Shift` or `Ctrl/Cmd` adds to the selection), and `Ctrl/Cmd+A` selects all.
- Move (including across tracks), delete, copy, cut, and paste every selected clip together. Pasting keeps the clips' relative timing and track spacing.

## [0.12.0] - 2026-11-29

- Drag the left or right edge of a timeline clip to change its length. The edge stops at the start and end of the source video or audio and at neighboring clips on the same track, so a clip with nothing left to reveal can only be shortened. Edges snap to the playhead and to clip edges on other tracks; hold `Alt` to turn snapping off.

## [0.11.0] - 2026-11-29

- Add global shortcuts to pause, resume, and stop recording while another app has focus (Windows `F9` and `F10`, macOS `Cmd+Shift+2` and `Cmd+Option+2`). Paused time is excluded from the recording bundle.
- Add per-clip cursor size, hiding, and motion offset for split cursor tracks.
- Keep the timing, trim, and track of Camtasia clips whose source is missing, and add **Relink Camtasia media** to connect same-named sources from a media folder at once.
- Import Camtasia text annotations as editable text, and restore pointer positions in supported Windows `.trec` screen clips with the standard arrow.
- Zoom the program monitor from 10% to 1600% (monitor `−` and `+` buttons, `Ctrl/Cmd`+wheel, or trackpad pinch), and pan it by dragging an empty area or with the middle button, or with the wheel. Click the zoom percentage to fit the view.

## [0.10.0] - 2026-11-28

- Add Zoom and pan regions to the Shapes tab. Set the area in the program monitor and the view smoothly zooms so the area fills the screen for that stretch; back-to-back regions pan between areas (preview and MP4).
- Add Blur regions and callouts to the Shapes tab. Blur hides the picture on the tracks below, and callouts have editable font size and alignment.
- Add Cursor highlight and Click effect to the Effects tab. On a recorded cursor clip they draw a yellow disc around the cursor and a red ring on each click (preview and MP4).
- Add clip speed (0.25× to 4×) for video and audio clips in Clip Properties. Audio keeps its pitch.
- Keep clip speed, crop, and rotation when importing Camtasia projects, and write speed, crop, and rotation on export. Zoom and blur regions are not exported.
- Add SRT subtitle import and export to the Interchange menu. Imported subtitles become text clips on a new top Subtitles track; UTF-8 and CP949 files are read.

## [0.9.0] - 2026-11-28

- Open a setup window at launch when FFmpeg is missing. **Download** fetches a public build (gyan.dev on Windows, martin-riedl.de on macOS), checks its published checksum, and installs it in the app data folder. **Media engine** in the status bar opens the same window, and downloads can be stopped.
- Add a **Stop** button to the MP4 export progress window that cancels rendering without leaving a partial file.
- Keep a recovery copy of unsaved changes every minute and offer to recover it after an unexpected exit.
- Update the README for current features and explain how to allow the app on first launch before code signing.
- Fix MP4 export failing with FFmpeg 8 and 9 (the removed `-filter_complex_script` option and clips combining scale keyframes with fades), and recorded cursors missing from exported video.
- Fix Windows recording folders and saved paths shown with a leading `\\?\`.
- Add timeline clip copy (`Ctrl/Cmd+C`), cut (`Ctrl/Cmd+X`), and paste (`Ctrl/Cmd+V`) via keyboard shortcuts and the timeline context menu.
- Apply transitions between touching clips across both sides of the cut, and support dropping front or ending transitions on a standalone clip.
- Show a vertical scrollbar in the timeline when tracks exceed the timeline height, and add a draggable splitter between the workspace and timeline that remembers the height.
- Allow editing track titles and choosing Active, Mute audio, Audio only, or Off per track (applied to preview, MP4 export, and Camtasia interchange).
- Keep the morph arrow when resetting transform inside a morphed clip, restoring only the pose at the current playhead frame.
- Add magnetic timeline snapping for clips and the playhead, clickable `−`/`+` zoom buttons, and morph start/end stops for clip head/tail navigation.
- Reflect noise reduction on timeline waveforms for clips with denoise enabled.
- Stop active recordings directly from the top Record button and add recording folder settings and shortcuts.

- Redraw zoomed timeline waveforms from the visible audio peaks so transients and silence stay sharp.

- Open Source Media automatically when a recording finishes and add the new recording group.
- Show MP4 render progress, pass number, size checks, and saving. For a size limit, adjust bitrate in both directions and retain the closest result under the limit.
- Add transform reset for visual clips and a personal media library. Make the crop control more recognizable in the program monitor.

- Show bottom-aligned audio waveforms on audio clips and over video thumbnails. Separate video and audio onto aligned tracks.
- Save the playhead frame as a canvas-resolution PNG to the project folder from the program monitor.

- Fit all timeline clips in the visible width with a button next to Zoom.
- Show the author, GitHub repository, and Chojema App Park links in About.
- Add Morph to the Animation tab. Record position, scale, rotation, and crop changes as diamond markers and interpolate them smoothly in MP4 exports.

- Choose the resolution (smaller sizes keep the aspect ratio), frame rate (30, 25, 24, 15), quality, and audio bitrate (96 to 320 kbps) in the MP4 export dialog; the settings are remembered.
- Set a maximum file size to keep the resolution while audio, frame rate, and bitrate are calculated to fit; files that come out larger are re-encoded at a lower bitrate so the limit always holds.
- Offer the GPU encoders that actually work on the machine (VideoToolbox on macOS; NVENC, Quick Sync, or AMF on Windows). If a GPU encoder cannot hold the size limit, the CPU re-encodes the file.

- Apply a recommended length (0.8 to 1.5 s) for each transition type and report it in the status bar. Timeline transition markers span the transition and show its length.
- Select a transition marker on the timeline to change its type or length, or remove it, in the right panel.
- Fix shapes and text boxes being added only to the media bin. Press an icon in the left panel to add one at the playhead, or drag it onto the timeline or canvas, at a default size; change color, text, size, and alignment in the right panel. The shape dialog is gone.

- Delete the range set with the playhead handles from every track: Delete leaves a gap and Alt+X closes it. Both are also in the timeline context menu.
- Double-click inside the range or on the playhead to clear it and return the range handles beside the playhead.
- Redraw the transport icons with a highlighted play button, rename Record to Record screen, and remove the Program monitor title above the canvas.

- Show left panel tabs as icons only, with their names on hover or keyboard focus.
- Remove the Object button from the media bin in favor of the Shapes tab, and call objects shapes throughout the interface.
- Add Fade, Fade through black, Wipe, Push, Circle, Dissolve, and Zoom transitions to the Transitions tab. Drag one between two touching clips on the timeline, or select the second clip and press it, then change its type or length or remove it. The transition moves from the last frame of the first clip into the next one, in preview and MP4 exports.

- Save each finished recording, with its screen, system audio, microphone, and cursor tracks and manifest, as one archive named after its start time (YYYY-MM-DD_HH-MM.caprec), in Recordings inside the install folder on Windows and in the app data folder on macOS.
- Show recordings and imported .caprec files as one expandable group in the media bin. Placing a group on the timeline puts each track on its own new track at its recorded timing, ready to edit separately; single tracks can also be dragged on their own.
- Widen the clip track number so projects with 256 or more tracks save correctly.

- Add an Effects tab to the left panel. Drag audio fade in, fade out, and noise reduction onto a timeline clip, or press one with a clip selected, then adjust or turn them off in the clip properties. Fades apply to preview and MP4 exports; noise reduction applies to MP4 exports.
- Add transport buttons that jump to the start and end of the clip under the playhead.
- Remove the Edit label from the top bar.

- Ask to save, discard, or cancel before closing the window, quitting (including Cmd+Q), creating or opening a project, or importing a Camtasia project with unsaved changes. These actions previously proceeded without asking.
- Remove the 32-track limit.
- Fix warning alerts after saving a recording or importing a Camtasia project not being shown.

- Snap objects to the work-area edges, centre lines, and centre while moving or resizing them in the program monitor, with guide lines. Hold Alt (Option) to place freely.

- Organize the left panel into vertical Source media, Shapes, Transitions, and Animation tabs. Edit fades and position and scale keyframes in their tabs.
- Mark the timeline range with [ and ], keep the range around the playhead, and scroll the timeline so the playhead stays visible.

- Select, move, resize proportionally, crop, and rotate timeline video, images, and objects directly in the program monitor. Edits persist in projects and MP4 exports.

- Add rectangles, ellipses, triangles, arrows, and multiline text boxes with editable colors, font sizes, and alignment.
- Animate clip position and scale with keyframes and apply fade-in and fade-out transitions in preview and MP4 exports.

- Preparing the first public release
- Integrated the recorder interface into the CapStudio app and installer
- Added timeline editing for imported video, images, and audio, a program monitor, project storage, and MP4 export.
- Integrated the recording control into the editor toolbar.

- Drag files from the desktop or media bin onto the timeline.
- Select an app window, monitor, all monitors, or custom region for recording, and identify connected monitors.
- Place video, images, audio, and text or rectangle objects on any track, with object overlays in preview and MP4 export.
- Save separate screen, system audio, microphone, and cursor tracks. Import and export editable Camtasia projects.
