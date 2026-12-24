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
DeepSeek maid version by **ZipZipPipe**. Upstream projects document the
character's fan-use terms as **CC BY-NC-SA 4.0** (attribution,
non-commercial, share-alike):
<https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans>.
The logos printed on the aprons belong to their respective companies and are
used only to indicate which colour scheme an outfit corresponds to; there is
no affiliation with or endorsement by those companies.

Polaris uses this appearance for non-commercial, non-endorsed fan use only,
keeps the creator credits and upstream notice, and does not register or claim
copyright, trademark, or other exclusive rights in the character, its name,
or the artwork. Those rights remain with their respective creators. If a
rights holder objects or asks for removal, remove or replace the assets
promptly.

## Studied or evaluated, not bundled

- `vlln/whale-girl` (MIT) — evaluated and integrated briefly, then replaced;
  its files are removed from the current tree.
- `PC2005-cloud/dsh-pet` — code MIT, community artwork CC BY-NC-SA 4.0;
  evaluated as a reference, not bundled.
- `zhouCode/dafeiyu-animation-kit` — code MIT; artwork rights stated by its
  author as unresolved; not used.

If any of these are added later, update this file and the corresponding
LICENSE files first.
