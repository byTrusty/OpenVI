# README media — OpenVI 0.32.34

The feature gallery was recorded again in the installed 0.32.34 desktop app. The
original README supplied the subjects and composition; its older UI footage is
not relabeled as a new build. Captures show the actual interface and render output.

| Media                          | Source and treatment                                                                                                                             |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `explorer.webp`                | The same `bk04_rfa1b_gfa_foyer_bench` asset selected under `levels.rpf → Models` in the current Explorer preview.                                |
| `vehicles.webp`, `vehicle.gif` | Current vehicle catalog and the user-selected red Coquette configuration, with fitted wheels, orbiting in the viewer.                            |
| `live-outfits.webp`            | Lucia in the outfit editor, including an actual brown-to-blonde hair-palette change.                                                             |
| `clothes.webp`                 | The original biker-jacket subject, filtered by `jacketbiker_fr1_003` and shown on a mannequin.                                                   |
| `weapon.webp`                  | The original `w_ar_adb_01` assembly subject with its parts controls; the unsupported follower is deselected in the preview.                      |
| `animation.gif`                | Current animation browser and actual playback of the original walking mannequin subject.                                                         |
| `text.webp`                    | The original `vice city` query and `I Vice City` entry, in the current text browser.                                                             |
| `live-world.webp`              | The user-recorded, fully loaded coastal fly-through at their chosen angle; cropped in time before nearby texture glitches.                       |
| `live-street.webp`             | Original palm-lined street: 1886, 1568, 6.4; afternoon light.                                                                                    |
| `live-day.webp`                | Actual time-of-day control changes over the skyline.                                                                                             |
| `live-beach.webp`              | Original coastline location: 2345, 1405, 42; afternoon light.                                                                                    |
| `live-layers.webp`             | Original intersection: 1905, 1445, 75; navigation and road overlays.                                                                             |
| `mod-viewer.webp`              | Current imported-vehicle workspace, named project groups, package-export controls and Buffalo6 Config 1 with wheels and its low factory spoiler. |
| `metadata-browser.webp`        | Current `Vehicles → Data → handling.data` record browser, filtered to Buffalo6.                                                                  |
| `workflow-proof.webp`          | Blue Trusty’s Marina in OpenVI’s Map preview, edited Buffalo6 in OpenVI, then the user’s actual game capture showing both.                       |
| `in-game-proof.webp`           | User-supplied 3440 × 1440 screenshot, resized proportionally.                                                                                    |

Recordings use the actual GPU/canvas output; no generated interface or game
footage is used. Fresh stills were captured with the pointer completely outside
the OpenVI window. Native canvas recordings exclude pointer overlays. A recorder
halo that spilled from the title bar into the blank breadcrumb background was
removed using the identical background pixels from a fresh off-window capture;
no labels, controls, models or textures were changed by that cleanup. Native 3D
clips are framed by the unchanged interface controls from the same view.
Lighting and outfit loops show genuine discrete app states. Source screenshots
are resized with Lanczos, and idle time is trimmed from the recordings.

The original media provides the timing baseline: 90 ms world frames, a 140 ms
lighting cadence, 6.2 fps vehicle rotation and 10 fps animation. Outfit holds use
multiples of the original 220 ms cadence. Most demos run for about 3–5 seconds;
the warehouse/vehicle/game proof is nine seconds. Captions outside the proof
image identify its stages.

Private contact details are obscured before the warehouse video is saved, and
the proof composition excludes that area. The supplied game shot already
obscures the complete number. Unredacted work captures, source game files and
intermediate recordings are excluded from this repository and preview package.

The native vehicle preview is a model/configuration preview. Its shader rendering
can differ from the game; it does not demonstrate working brake controls or
validated damage behavior. Those checks remain separate.

OpenVI’s original features and showcase concept are credited to Théo BIET and
contributors. See the repository README and license for attribution.

## Marina Edit Mode comparison

`marina-edit-mode.webp` shows an actual Edit Mode off/on comparison at a fixed
camera in OpenVI 0.32.34. Both states retain the original blue walls; the roof
letters and sign replacements change from Brian’s to Trusty’s. Each state runs
for 2.16 seconds at the gallery’s 90 ms frame cadence. The pointer is completely
outside OpenVI during both captures. Clear labels are outside the app image.
Only the edited personal number on the two readable roadside signs is blurred,
before those frames are saved. The original stock phone numbers are retained.
The comparison changes the Map preview, not the installed imports’ enabled states.
