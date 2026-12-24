# Third-party notices / 第三方内容来处

Polaris's own source code is MIT-licensed (see `LICENSE`). Third-party code
and artwork included with the repository remain under their own licenses and
credits.

## 大肥鱼鲸鱼娘桌宠 rig — Pal-AI-Lab/Coopanion

- Upstream project: <https://github.com/Pal-AI-Lab/Coopanion>
- Official project page: <https://coo.palailab.org>; official license notice:
  <https://coo.palailab.org/assets/AGPL-3.0.txt>; official whale artwork
  notice: <https://coo.palailab.org/assets/whale-notices.txt>
- Package path upstream: `packages/cortico-world-desktop-pet/`
- License of the included code: **AGPL-3.0-or-later**. The upstream license
  and the package's third-party notice are kept verbatim at
  `public/coopanion/LICENSE` and `public/coopanion/THIRD_PARTY_NOTICES.md`.
- Included code (unmodified upstream files in `public/coopanion/web/`):
  `kit/rig.js`, `kit/body.js`, `whale/figure.js`, `whale/model.json`,
  `whale/figure.json`, and the default-scheme `whale/tex/*.png` and
  `whale/feat/*.png` artwork.
- Local integration: `src/DafeiyuWhaleRig.tsx` is Polaris's own adapter that
  maps Polaris pet modes to the kit's listening / thinking / talk /
  expressions / motions and makes the walking camera follow the body across a
  wide virtual stage. No upstream source file is edited.
- License note: because the desktop-pet portion includes AGPL code, anyone
  distributing the combined application must satisfy AGPL-3.0-or-later for
  that portion (source available, same license, notices preserved). Polaris is
  developed as a public open-source project with its full source in this
  repository. Do not relicense or redistribute the bundled pet portion as
  MIT-only or closed source.

### 二创角色 / fan artwork

The 大肥鱼 / 鲸鱼娘 character is a community fan character, not an official
DeepSeek character. The upstream notice says the whale textures were generated
with ChatGPT from a reference image and split into layers; they are **not**
covered by AGPL. Credits: original concept **溟月** by **上善无形**;
DeepSeek maid version by **ZipZipPipe**. Upstream projects state the
character's image license as **CC BY-NC-SA 4.0**:
<https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans>.
The logos printed on the aprons belong to their respective companies and are
used only to indicate which colour scheme an outfit corresponds to; there is
no affiliation with or endorsement by those companies.

Polaris treats this appearance as **开源二创，保留原作者署名与许可**
(open-source fan creation with original creator credits and upstream license
preserved). The creator credits above and the upstream notice are kept; the
character and artwork remain with their respective creators. If a rights
holder objects or asks for removal, remove or replace the assets promptly.

**Polaris additions / 标明改动：** Polaris does not edit the upstream rig's
geometry, layers, textures or model files. The following are Polaris's own
presentation and reaction layers stacked around the unmodified rig: the
Coopanion adapter (`src/DafeiyuWhaleRig.tsx`), the CSS-only beauty layer
(soft halo, twinkling stardust, colour-grade/rim-light filter on the rendered
SVG), and the hand-written reaction overlays in `src/PetApp.tsx` / `src/pet.css`
(landing rings, dust, sweat, pain stars, tears, dizzy orbits, spin orbit,
speed arcs, emote stickers and speech bubbles). These additions are described
here so the changes are identified; the fan character and upstream artwork
remain under the creators' credits and the image license stated above
(attribution, indicate changes, non-commercial, share-alike).

## Studied or evaluated, not bundled

- `vlln/whale-girl` (MIT) — evaluated and integrated briefly, then replaced;
  its files are removed from the current tree.
- `PC2005-cloud/dsh-pet` — code MIT, community artwork CC BY-NC-SA 4.0;
  evaluated as a reference, not bundled.
- `zhouCode/dafeiyu-animation-kit` — code MIT; artwork rights stated by its
  author as unresolved; not used.

If any of these are added later, update this file and the corresponding
LICENSE files first.
